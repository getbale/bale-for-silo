//! When a reading says enough, when a test is due, and which test the server offers.

use super::*;
use crate::playback_calls::session::Capabilities;
use crate::player_session::features::Limits;

const DAY: i64 = 24 * 60 * 60 * 10_000_000;
/// 2026-11-14, 12:00 in UTC.
const NOW: i64 = 17_946_576_000_000_000;

fn schedule() -> Schedule {
    Schedule {
        probe: format!("https://silo.test{PROBE}"),
        target_kbps: Some(115_000),
        is_automatic: true,
        max_age: Duration::from_secs(7 * 24 * 60 * 60),
    }
}

fn state(json: Value) -> ConnectionState {
    serde_json::from_value(json).unwrap()
}

fn at(ticks: i64) -> String {
    crate::app_session::moment::text(ticks / 10_000).unwrap()
}

fn probe(kbps: i32, lower_bound: bool, ago: i64) -> ConnectionState {
    let measured_at = at(NOW - ago);
    state(
        json!({ "probe": { "kbps": kbps, "lower_bound": lower_bound, "measured_at": measured_at } }),
    )
}

#[test]
fn the_debug_server_gets_what_is_known_line_by_line() {
    let state = state(json!({
        "connection": "c",
        "probe": { "kbps": 48000, "lower_bound": true, "measured_at": at(NOW - DAY), "transport": "wifi" },
        "playback_sample": { "kbps": 52000 },
        "learned_limit": { "kbps": 44000, "observed_at": at(NOW) },
        "auto_budget_kbps": 35000,
    }));
    let known = Known {
        schedule: Some(schedule()),
        state: Some(state),
        held_until: Some(NOW),
        last_test: "48 Mbps Accepted".into(),
        ..Known::default()
    };
    let expected = "\
Schedule: target=115000 kbps automatic=true max_age=7.0 d
Connection: c budget=35000 kbps
Probe: 48000 kbps lower_bound=true transport=wifi age=1440 min
Playback sample: 52000 kbps age=?
Learned limit: 44000 kbps
Metered: false held_until=2026-11-14T12:00:00+00:00
Start estimate: 48000 kbps
Last test: 48 Mbps Accepted
";
    assert_eq!(known.lines(NOW), expected);
    let nothing = "\
Schedule: none (no connection_speed_v1 or not read yet)
Connection: unknown budget=none kbps
Metered: false held_until=none
Start estimate: none kbps
Last test: none
";
    assert_eq!(Known::default().lines(NOW), nothing);
    let metered = Known {
        is_metered: true,
        ..known
    };
    assert!(metered.lines(NOW).contains("Start estimate: none kbps"));
}

#[test]
fn an_exact_result_says_enough_and_a_lower_bound_only_at_the_target() {
    assert_eq!(at(NOW), "2026-11-14T12:00:00+00:00");
    let proves = |state: &ConnectionState| schedule().is_proven_by(state, NOW);
    assert!(proves(&probe(48_000, false, DAY)));
    assert!(!proves(&probe(100_000, true, DAY)));
    assert!(proves(&probe(115_000, true, DAY)));
    // What a play saw is a lower bound too.
    let sample =
        |kbps| state(json!({ "playback_sample": { "kbps": kbps, "measured_at": at(NOW) } }));
    assert!(proves(&sample(120_000)));
    assert!(!proves(&sample(100_000)));
    // Without a target any result that isn't old says enough.
    let without = Schedule {
        target_kbps: None,
        ..schedule()
    };
    assert!(without.is_proven_by(&probe(100_000, true, DAY), NOW));
    assert!(!without.is_proven_by(&ConnectionState::default(), NOW));
}

#[test]
fn a_result_is_current_for_as_long_as_the_server_says() {
    let proves = |ago| schedule().is_proven_by(&probe(48_000, false, ago), NOW);
    assert!(proves(7 * DAY - 10_000_000));
    assert!(!proves(7 * DAY));
    // The server's clock may be a little ahead.
    assert!(proves(-5 * 60 * 10_000_000));
    assert!(!proves(-5 * 60 * 10_000_000 - 10_000_000));
    let undated = state(json!({ "probe": { "kbps": 48_000 } }));
    assert!(!schedule().is_proven_by(&undated, NOW));
}

#[test]
fn a_test_is_due_unless_the_server_is_against_it() {
    let none = ConnectionState::default();
    assert!(schedule().is_test_due(&none, NOW, None));
    let manual = Schedule {
        is_automatic: false,
        ..schedule()
    };
    assert!(!manual.is_test_due(&none, NOW, None));
    assert!(!schedule().is_test_due(&none, NOW, Some(NOW + 1)));
    assert!(schedule().is_test_due(&none, NOW, Some(NOW)));
    assert!(!schedule().is_test_due(&probe(48_000, false, DAY), NOW, None));
}

/// What a server that says this offers, by its address and the parts that differ.
fn offered(server: &str, changes: Value) -> Option<Schedule> {
    let mut said = capabilities();
    let changes = changes.as_object().unwrap().clone();
    said.as_object_mut().unwrap().extend(changes);
    let answers = TestServer::start(move |_| with(&said));
    let session = signed_in(&answers.base, |_| panic!("nothing is renewed here"));
    let offer = session.with_login(
        &Stop::default(),
        crate::playback_calls::session::capabilities,
    );
    Schedule::of(&offer.unwrap().unwrap(), server)
}

#[test]
fn the_test_must_be_on_this_server() {
    let server = "https://silo.example.com";
    let at = |url: &str| offered(server, json!({ "bandwidth_probe_url": url })).map(|it| it.probe);
    let own = format!("{server}{PROBE}");
    assert_eq!(at(PROBE).as_deref(), Some(&*own));
    assert_eq!(at(&own).as_deref(), Some(&*own));
    for other in [
        "https://elsewhere.example.net/probe",
        "http://silo.example.com/probe",
        "https://silo.example.com:8443/probe",
        "//elsewhere.example.net/probe",
        "",
        "  ",
    ] {
        assert_eq!(at(other), None, "{other}");
    }
    // The same with encryption is another server, and would get the login.
    let secure = json!({ "bandwidth_probe_url": own });
    assert_eq!(offered("http://silo.example.com", secure), None);
}

#[test]
fn what_the_server_leaves_open_is_as_usual() {
    let changes = json!({
        "bandwidth_probe_target_kbps": 0, "bandwidth_probe_automatic": null, "bandwidth_probe_max_age_seconds": -1,
    });
    let schedule = offered("https://silo.test", changes).unwrap();
    assert_eq!(schedule.target_kbps, None);
    assert!(schedule.is_automatic);
    assert_eq!(schedule.max_age, Duration::from_secs(7 * 24 * 60 * 60));
    let changes = json!({ "bandwidth_probe_target_kbps": 5_000_000_000_i64 });
    let schedule = offered("https://silo.test", changes).unwrap();
    assert_eq!(schedule.target_kbps, Some(1_000_000));
    for features in [json!(null), json!(["connection_speed_v1"])] {
        let changes = json!({ "features": features });
        assert_eq!(offered("https://silo.test", changes), None);
    }
}

#[test]
fn the_probe_is_asked_for_a_size() {
    let address = |probe: &str| {
        let probe = probe.to_owned();
        Schedule {
            probe,
            ..schedule()
        }
        .address(5)
    };
    assert_eq!(address("https://silo.test/p"), "https://silo.test/p?size=5");
    assert_eq!(
        address("https://silo.test/p?key=a&size=9&b"),
        "https://silo.test/p?key=a&b&size=5"
    );
}

#[test]
fn settings_gets_the_state_as_it_shows_it() {
    let json = json!({
        "connection": "c",
        "probe": { "kbps": 48_000, "lower_bound": true, "measured_at": "2026-11-14T13:00:00+01:00", "transport": "wifi" },
        "playback_sample": { "kbps": 52_000 },
        "learned_limit": { "kbps": 44_000, "observed_at": "2026-10-17T20:00:00Z", "expires_at": null },
        "auto_budget_kbps": 35_000,
    });
    let read = state(json);
    assert_eq!(read.limit_learned_at(), Some(1_792_267_200));
    let shown = read.shown(Some((10, 18)));
    let probe = shown.probe.unwrap();
    assert_eq!(probe.measured_at_ticks, Some(NOW + 621_355_968_000_000_000));
    assert_eq!(shown.playback_sample.unwrap().measured_at_ticks, None);
    let limit = shown.learned_limit.unwrap();
    assert_eq!(
        (limit.observed_month, limit.observed_day),
        (Some(10), Some(18))
    );
}

fn known(state: ConnectionState) -> Known {
    Known {
        state: Some(state),
        ..Known::default()
    }
}

/// What a start says at `NOW` to a server that offers this.
fn start(known: &Known, offer: Value, limits: Limits) -> (bool, Option<i32>) {
    let offer = Capabilities {
        features: serde_json::from_value(offer["features"].clone()).unwrap(),
        bandwidth_probe_url: Some(offer["probe"].as_str().unwrap_or(PROBE).to_owned()),
        ..Capabilities::default()
    };
    let told = at_start(known, &offer, "https://silo.test", limits, NOW);
    assert_eq!(told.limits.ignored, limits.ignored);
    (told.sends_estimates, told.estimate_kbps)
}

fn both() -> Value {
    json!({ "features": ["buffering_quality_v1", "connection_speed_v1"] })
}

#[test]
fn a_start_sends_the_highest_reading_that_is_current() {
    let says = |json: Value| start(&known(state(json)), both(), Limits::default());
    let probe = |kbps, ago| json!({ "kbps": kbps, "measured_at": at(NOW - ago) });
    let (two, one) = (probe(51_200, DAY / 12), probe(48_000, DAY));
    let higher_sample = json!({ "probe": one, "playback_sample": two });
    assert_eq!(says(higher_sample), (true, Some(51_200)));
    let higher_probe = json!({ "probe": two, "playback_sample": one });
    assert_eq!(says(higher_probe), (true, Some(51_200)));
    let old_probe = json!({ "probe": probe(90_000, 8 * DAY), "playback_sample": one });
    assert_eq!(says(old_probe), (true, Some(48_000)));
    // The server fills in its own when there is none.
    assert_eq!(
        says(json!({ "probe": probe(48_000, 8 * DAY) })),
        (true, None)
    );
    assert_eq!(says(json!({})), (true, None));
    let unknown = start(&Known::default(), both(), Limits::default());
    assert_eq!(unknown, (true, None));
}

#[test]
fn a_reading_that_no_connection_has_is_not_sent() {
    let says = |kbps| start(&known(probe(kbps, false, DAY)), both(), Limits::default());
    assert_eq!(says(99), (true, None));
    assert_eq!(says(100), (true, Some(100)));
    assert_eq!(says(1_000_000), (true, Some(1_000_000)));
    assert_eq!(says(1_000_001), (true, None));
}

#[test]
fn a_start_sends_nothing_to_a_server_without_the_test_or_on_a_metered_connection() {
    let mut known = known(probe(48_000, false, DAY));
    let limits = Limits::default();
    for features in [
        json!([]),
        json!(["buffering_quality_v1"]),
        json!(["connection_speed_v1"]),
    ] {
        assert_eq!(
            start(&known, json!({ "features": features }), limits),
            (false, None)
        );
    }
    known.is_metered = true;
    assert_eq!(start(&known, both(), limits), (false, None));
}

#[test]
fn a_test_on_another_server_leaves_only_the_estimate_out() {
    let mut offer = both();
    offer["probe"] = json!("https://elsewhere.test/probe");
    let known = known(probe(48_000, false, DAY));
    assert_eq!(start(&known, offer, Limits::default()), (true, None));
}

#[test]
fn a_debug_play_without_limits_sends_no_estimate() {
    let limits = Limits {
        ignored: true,
        ..Limits::default()
    };
    let known = known(probe(48_000, false, DAY));
    assert_eq!(start(&known, both(), limits), (true, None));
}
