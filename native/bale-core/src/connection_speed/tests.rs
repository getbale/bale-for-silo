//! What a check, a read and a test ask of a server, in which order, and what is known afterwards.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::*;
use crate::sign_in::tests::signed_in;
use crate::test_http::{Reply, Request, TestServer};

mod rules;

const CAPABILITIES: &str = "/api/v2/playback/capabilities";
const CONNECTION: &str = "/api/v2/playback/connection";
const PROBE: &str = "/api/v2/playback/bandwidth-probe";
const RESULTS: &str = "/api/v2/playback/bandwidth-probe/results";
const LIMIT: &str = "/api/v2/playback/connection/learned-limit";

const UNMETERED: Network = Network {
    is_metered: false,
    transport: Transport::Wifi,
};
const METERED: Network = Network {
    is_metered: true,
    transport: Transport::Cellular,
};

#[derive(Default)]
struct Around {
    is_away: AtomicBool,
    changes: AtomicUsize,
    log: Mutex<Vec<String>>,
}

impl App for Arc<Around> {
    fn is_away(&self) -> bool {
        self.is_away.load(Ordering::Relaxed)
    }

    fn changed(&self) {
        self.changes.fetch_add(1, Ordering::Relaxed);
    }

    fn log(&self, line: &str) {
        self.log.lock().unwrap().push(line.to_owned());
    }

    fn failed(&self, line: &str) {
        self.log(line);
    }
}

/// A server, somebody who is signed in there, and the app around.
struct Setting {
    server: TestServer,
    session: ApiSession,
    around: Arc<Around>,
    speed: Arc<ConnectionSpeed>,
}

/// The request itself goes out; a probe that is answered counts as 48 Mbps.
fn quick_download(
    session: &ApiSession,
    test: &Stop,
    arguments: &SpeedTestArguments,
) -> Result<SpeedTestAnswer, ApiError> {
    let mut answer = download(session, test, arguments)?;
    if answer.report.is_some() {
        let result = json!({ "kbps": 48_000, "lower_bound": false, "bytes": 30_000_000, "duration_ms": 5_000 });
        let report = json!({ "result": result, "window_kbps": [] });
        answer.report = Some(RawValue::from_string(report.to_string()).unwrap());
    }
    Ok(answer)
}

fn setting(reply: impl Fn(&Request) -> Option<Reply> + Send + Sync + 'static) -> Setting {
    let server = TestServer::start(move |request| {
        reply(request).unwrap_or_else(|| match request.path() {
            CAPABILITIES => with(&capabilities()),
            CONNECTION => with(&json!({ "connection": "c" })),
            PROBE => Reply::ok(vec![7; 64]),
            _ => Reply::status(204),
        })
    });
    let session = signed_in(&server.base, |_| panic!("nothing is renewed here"));
    let around = Arc::<Around>::default();
    let speed = ConnectionSpeed {
        settle: Duration::ZERO,
        download: quick_download,
        ..ConnectionSpeed::new(Box::new(around.clone()))
    };
    Setting {
        server,
        session,
        around,
        speed: Arc::new(speed),
    }
}

fn usual() -> Setting {
    setting(|_| None)
}

fn with(json: &Value) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: json.to_string().into_bytes(),
    }
}

fn capabilities() -> Value {
    json!({
        "features": ["buffering_quality_v1", "connection_speed_v1"], "bandwidth_probe_url": PROBE,
        "bandwidth_probe_target_kbps": 115_000, "bandwidth_probe_automatic": true, "bandwidth_probe_max_age_seconds": 604_800,
    })
}

/// A state with a test's result of this moment.
fn proven() -> Value {
    let now = crate::app_session::moment::text(now() / 10_000).unwrap();
    let probe =
        json!({ "kbps": 48_000, "lower_bound": false, "measured_at": now, "transport": "wifi" });
    json!({ "connection": "c", "probe": probe, "auto_budget_kbps": 38_400 })
}

impl Setting {
    fn check(&self, why: Why) {
        self.speed.check(&self.session, UNMETERED, why);
    }

    fn paths(&self) -> Vec<String> {
        let requests = self.server.requests().into_iter();
        requests.map(|request| request.path().to_owned()).collect()
    }

    fn log(&self) -> Vec<String> {
        self.around.log.lock().unwrap().clone()
    }

    fn changes(&self) -> usize {
        self.around.changes.load(Ordering::Relaxed)
    }

    fn use_profile(&self, name: &str) {
        let sign_in = self.session.sign_in().unwrap();
        sign_in.use_profile(Some(name.into()), None);
    }
}

/// A server that holds its answer to one path until the test lets it go.
fn held(path: &'static str) -> (Setting, Receiver<()>, Sender<()>) {
    let (arrived, arrives) = channel();
    let (release, released) = channel::<()>();
    let both = Mutex::new((arrived, released));
    let setting = setting(move |request| {
        if request.path() == path {
            let both = both.lock().unwrap();
            both.0.send(()).unwrap();
            _ = both.1.recv();
        }
        None
    });
    (setting, arrives, release)
}

#[test]
fn a_check_reads_tests_reports_and_reads_back() {
    let setting = usual();
    setting.check(Why::SignIn);
    let expected = [
        CAPABILITIES,
        CONNECTION,
        PROBE,
        RESULTS,
        CAPABILITIES,
        CONNECTION,
    ];
    assert_eq!(setting.paths(), expected);
    let requests = setting.server.requests();
    assert_eq!(requests[2].target, format!("{PROBE}?size=100000000"));
    assert_eq!(
        String::from_utf8(requests[3].body.clone()).unwrap(),
        r#"{"kbps":48000,"bytes":30000000,"duration_ms":5000,"transport":"wifi","lower_bound":false,"manual":false}"#
    );
    assert_eq!(setting.speed.known().last_test, "48 Mbps Accepted");
    assert_eq!(
        setting.log(),
        [
            "connection speed: Quick test 48000 kbps lower_bound=false bytes=30000000 ms=5000 transport=wifi report=Accepted"
        ]
    );
    // What was read, and what the test changed.
    assert_eq!(setting.changes(), 2);
}

#[test]
fn a_connection_that_is_known_is_not_tested() {
    let setting = setting(|request| (request.path() == CONNECTION).then(|| with(&proven())));
    setting.check(Why::Foreground);
    assert_eq!(setting.paths(), [CAPABILITIES, CONNECTION]);
    let known = setting.speed.known();
    assert_eq!(known.state.unwrap().probe.unwrap().kbps, 48_000);
    assert_eq!(known.schedule.unwrap().target_kbps, Some(115_000));
    let line = "connection speed: foreground current reading proves the link";
    assert_eq!(setting.log(), [line]);
}

#[test]
fn a_metered_network_is_not_even_asked_about() {
    let setting = usual();
    setting.speed.check(&setting.session, METERED, Why::Network);
    assert!(setting.paths().is_empty());
    assert!(setting.speed.known().is_metered);
    assert_eq!(setting.changes(), 1);
    let line = "connection speed: network skipped (metered)";
    assert_eq!(setting.log(), [line]);
    // Settings reads there too: the learned limit has a row.
    setting.speed.read(&setting.session, METERED);
    assert_eq!(setting.paths(), [CAPABILITIES, CONNECTION]);
    assert!(setting.speed.known().is_metered);
}

#[test]
fn without_a_profile_nothing_is_checked() {
    let setting = usual();
    let sign_in = setting.session.sign_in().unwrap();
    sign_in.use_profile(None, None);
    setting.check(Why::Network);
    let nobody = ApiSession::of_nobody();
    setting.speed.check(&nobody, UNMETERED, Why::Network);
    assert!(setting.paths().is_empty());
}

#[test]
fn a_server_without_the_test_is_not_asked_for_more() {
    let setting = setting(|request| {
        (request.path() == CAPABILITIES)
            .then(|| with(&json!({ "features": ["buffering_quality_v1"] })))
    });
    setting.check(Why::SignIn);
    assert_eq!(setting.paths(), [CAPABILITIES]);
    let line = "connection speed: sign-in no reading (server feature off or read failed)";
    assert_eq!(setting.log(), [line]);
}

#[test]
fn a_refused_state_is_no_failure_and_keeps_the_last_one() {
    let is_refusing = Arc::new(AtomicBool::new(false));
    let refuses = is_refusing.clone();
    let setting = setting(move |request| {
        let is_refused = refuses.load(Ordering::Relaxed);
        (request.path() == CONNECTION).then(|| match is_refused {
            true => Reply::status(404),
            false => with(&proven()),
        })
    });
    setting.check(Why::SignIn);
    is_refusing.store(true, Ordering::Relaxed);
    setting.check(Why::Foreground);
    assert!(setting.speed.known().state.unwrap().probe.is_some());
    assert!(setting.log()[1].contains("foreground no reading"));
}

#[test]
fn a_check_that_fails_says_no_more_than_how() {
    let setting = setting(|request| (request.path() == CAPABILITIES).then(|| Reply::status(500)));
    setting.check(Why::Debug);
    let line = "connection speed: debug check failed (refused)";
    assert_eq!(setting.log(), [line]);
}

#[test]
fn nothing_is_tested_while_a_film_plays_or_bale_is_away() {
    let setting = usual();
    setting.speed.film_starts();
    setting.speed.film_starts();
    setting.speed.film_ends();
    setting.check(Why::SignIn);
    assert_eq!(setting.paths(), [CAPABILITIES, CONNECTION]);
    setting.speed.film_ends();
    // One end too many doesn't count for the next film.
    setting.speed.film_ends();
    setting.around.is_away.store(true, Ordering::Relaxed);
    setting.check(Why::Network);
    assert_eq!(setting.server.count(|request| request.path() == PROBE), 0);
    setting.around.is_away.store(false, Ordering::Relaxed);
    setting.check(Why::Foreground);
    assert_eq!(setting.server.count(|request| request.path() == PROBE), 1);
}

/// Runs a check whose test is on its way as `meanwhile` happens.
fn interrupted(meanwhile: impl FnOnce(&Setting)) -> Setting {
    let (setting, arrives, release) = held(PROBE);
    std::thread::scope(|scope| {
        let check = scope.spawn(|| setting.check(Why::SignIn));
        arrives.recv().unwrap();
        meanwhile(&setting);
        // The test ends although the server still says nothing.
        if setting
            .speed
            .state()
            .test
            .as_ref()
            .is_some_and(|test| test.is_stopped())
        {
            check.join().unwrap();
        }
        drop(release);
    });
    setting
}

#[test]
fn a_film_and_leaving_bale_end_the_test() {
    for end in [ConnectionSpeed::film_starts, ConnectionSpeed::end_test] {
        let setting = interrupted(|setting| end(&setting.speed));
        assert_eq!(setting.paths(), [CAPABILITIES, CONNECTION, PROBE]);
        assert_eq!(setting.speed.known().last_test, "cancelled");
        let line = "connection speed: Quick test cancelled";
        assert_eq!(setting.log(), [line]);
        assert!(setting.speed.state().test.is_none());
    }
}

#[test]
fn a_new_test_takes_the_place_of_the_one_that_runs() {
    let setting = usual();
    let first = setting.speed.take_place(Kind::Quick).unwrap();
    let second = setting.speed.take_place(Kind::Accurate).unwrap();
    assert!(first.is_stopped() && !second.is_stopped());
    // A film that came in between counts, although there was no test for it to end.
    setting.speed.film_starts();
    assert!(second.is_stopped());
    assert!(setting.speed.take_place(Kind::Accurate).is_none());
}

#[test]
fn a_busy_server_is_left_alone() {
    for (header, wait) in [("45", 45), ("0", 1), ("nonsense", 30), ("2147483648", 30)] {
        let setting = setting(move |request| {
            (request.path() == PROBE).then(|| Reply::Full {
                status: 429,
                headers: vec![("Retry-After".into(), header.into())],
                body: Vec::new(),
            })
        });
        let before = now();
        setting.check(Why::SignIn);
        let known = setting.speed.known();
        assert_eq!(known.last_test, format!("rate-limited {wait}s"));
        let held = known.held_until.unwrap() - before;
        assert!((wait * 10_000_000..(wait + 5) * 10_000_000).contains(&held));
        // Also for the server's other profiles.
        setting.use_profile("other");
        setting.check(Why::SignIn);
        assert_eq!(setting.server.count(|request| request.path() == PROBE), 1);
        // The viewer may ask all the same.
        let notice = setting.speed.test_for_settings(&setting.session, UNMETERED);
        let notice = notice.unwrap();
        assert_eq!(notice.kind, ConnectionSpeedNoticeKind::TryAgain);
        assert_eq!(notice.retry_after_ms, Some(wait * 1000));
    }
}

#[test]
fn another_login_was_not_told_to_wait() {
    let setting = usual();
    setting.check(Why::SignIn);
    setting.speed.state().known.held_until = Some(i64::MAX);
    let other = signed_in(&setting.server.base, |_| panic!("nothing is renewed here"));
    setting.speed.check(&other, UNMETERED, Why::SignIn);
    assert_eq!(setting.server.count(|request| request.path() == PROBE), 2);
}

#[test]
fn another_profile_begins_without_a_reading() {
    let answers = AtomicUsize::new(0);
    let setting = setting(move |request| {
        let is_first = request.path() == CONNECTION && answers.fetch_add(1, Ordering::Relaxed) == 0;
        (request.path() == CONNECTION).then(|| match is_first {
            true => with(&proven()),
            false => Reply::Drop,
        })
    });
    setting.check(Why::SignIn);
    // The same profile again keeps what is known.
    setting.use_profile("profile");
    setting.speed.read(&setting.session, UNMETERED);
    assert!(setting.speed.known().state.is_some());
    let before = setting.changes();
    setting.use_profile("other");
    setting
        .speed
        .check(&setting.session, UNMETERED, Why::SignIn);
    // The check fails, and still says that nothing is known.
    assert_eq!(setting.changes(), before + 1);
    let known = setting.speed.known();
    assert_eq!(known.state, None);
    assert_eq!(known.whose, Whose::of(&setting.session));
}

#[test]
fn what_the_server_says_of_a_viewer_who_left_is_dropped() {
    let (setting, arrives, release) = held(CONNECTION);
    std::thread::scope(|scope| {
        scope.spawn(|| setting.check(Why::SignIn));
        arrives.recv().unwrap();
        setting.use_profile("other");
        drop(release);
    });
    let known = setting.speed.known();
    assert_eq!((known.schedule, known.state), (None, None));
    assert_eq!(setting.paths(), [CAPABILITIES, CONNECTION]);
}

#[test]
fn settings_test_is_exact_and_the_viewers_own() {
    let setting = usual();
    let notice = setting.speed.test_for_settings(&setting.session, UNMETERED);
    assert_eq!(notice, None);
    let requests = setting.server.requests();
    assert_eq!(requests[2].target, format!("{PROBE}?size=1000000000"));
    let body: Value = serde_json::from_slice(&requests[3].body).unwrap();
    assert_eq!(body["manual"], true);
    assert!(!setting.speed.known().is_testing);
}

#[test]
fn settings_shows_that_the_test_runs_until_it_is_over() {
    let (setting, arrives, release) = held(PROBE);
    std::thread::scope(|scope| {
        let test = scope.spawn(|| setting.speed.test_for_settings(&setting.session, UNMETERED));
        arrives.recv().unwrap();
        assert!(setting.speed.known().is_testing);
        // Another login doesn't end it.
        setting.speed.film_starts();
        let notice = test.join().unwrap().unwrap();
        assert_eq!(notice.kind, ConnectionSpeedNoticeKind::StopPlayback);
        drop(release);
    });
    assert!(!setting.speed.known().is_testing);
}

#[test]
fn settings_says_why_there_is_no_result() {
    use ConnectionSpeedNoticeKind::{Failed, NotSaved, StopPlayback};
    let notice_of = |setting: &Setting| {
        let notice = setting.speed.test_for_settings(&setting.session, UNMETERED);
        notice.unwrap()
    };
    let fails = |path: &'static str, status| {
        setting(move |request| (request.path() == path).then(|| Reply::status(status)))
    };
    for (path, status, kind) in [
        (CAPABILITIES, 500, Failed),
        (PROBE, 404, Failed),
        (RESULTS, 422, NotSaved),
        (RESULTS, 500, NotSaved),
    ] {
        let setting = fails(path, status);
        let expected = Notice {
            kind,
            retry_after_ms: None,
        };
        assert_eq!(notice_of(&setting), expected, "{path} {status}");
    }
    // A result that the server refused is not read back.
    let refused = fails(RESULTS, 422);
    notice_of(&refused);
    assert_eq!(refused.paths().last().unwrap(), RESULTS);
    assert_eq!(refused.speed.known().last_test, "48 Mbps Refused");
    let lost = fails(RESULTS, 500);
    notice_of(&lost);
    assert_eq!(lost.paths().last().unwrap(), CONNECTION);
    assert_eq!(lost.speed.known().last_test, "48 Mbps TransportFailure");

    let playing = usual();
    playing.speed.film_starts();
    assert_eq!(notice_of(&playing).kind, StopPlayback);
    assert!(playing.paths().is_empty());
}

#[test]
fn a_download_without_a_result_measured_nothing() {
    let mut setting = usual();
    Arc::get_mut(&mut setting.speed).unwrap().download = download;
    setting.check(Why::SignIn);
    assert_eq!(setting.paths(), [CAPABILITIES, CONNECTION, PROBE]);
    assert_eq!(setting.speed.known().last_test, "measured nothing");
    let line = "connection speed: Quick test measured nothing";
    assert_eq!(setting.log(), [line]);
}

#[test]
fn a_reset_forgets_the_limit_before_the_next_read() {
    let status = Arc::new(AtomicUsize::new(500));
    let answers = status.clone();
    let setting = setting(move |request| match request.path() {
        LIMIT => Some(Reply::status(answers.load(Ordering::Relaxed) as u16)),
        CONNECTION => Some(with(&json!({
            "learned_limit": { "kbps": 44_100, "observed_at": "2026-10-17T16:21:40Z", "expires_at": null },
            "auto_budget_kbps": 35_280,
        }))),
        _ => None,
    });
    setting.speed.read(&setting.session, UNMETERED);
    assert!(!setting.speed.reset_limit(&setting.session));
    assert!(setting.speed.known().state.unwrap().learned_limit.is_some());
    status.store(204, Ordering::Relaxed);
    assert!(setting.speed.reset_limit(&setting.session));
    let state = setting.speed.known().state.unwrap();
    assert_eq!(
        (state.learned_limit, state.auto_budget_kbps),
        (None, Some(35_280))
    );
    let last = setting.server.requests().pop().unwrap();
    assert_eq!((&*last.method, last.path()), ("DELETE", LIMIT));
}

#[test]
fn a_link_says_what_it_costs_and_how_it_travels() {
    let ethernet = Link {
        adapter: Some(6),
        ..Link::default()
    };
    // The kind of the connection counts before its adapter's.
    let wifi = Link {
        is_wifi: true,
        ..ethernet
    };
    let cellular = Link {
        is_cellular: true,
        ..ethernet
    };
    let of = |adapter| Link {
        adapter,
        ..Link::default()
    };
    for (link, is_metered, transport) in [
        (wifi, false, Transport::Wifi),
        (cellular, true, Transport::Cellular),
        (ethernet, false, Transport::Ethernet),
        (of(Some(71)), false, Transport::Other),
        (of(None), false, Transport::Other),
    ] {
        let network = Network {
            is_metered,
            transport,
        };
        assert_eq!(Network::from(link), network, "{link:?}");
        for costs in [
            Link {
                is_limited: true,
                ..link
            },
            Link {
                is_roaming: true,
                ..link
            },
            Link {
                is_over_limit: true,
                ..link
            },
        ] {
            assert!(Network::from(costs).is_metered, "{costs:?}");
        }
    }
}
