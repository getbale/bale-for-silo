//! When a reading says enough, when a test is due, and which test the server offers.

use super::*;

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
fn settings_and_the_player_get_the_state_as_they_read_it() {
    let json = json!({
        "connection": "c",
        "probe": { "kbps": 48_000, "lower_bound": true, "measured_at": "2026-11-14T13:00:00+01:00", "transport": "wifi" },
        "playback_sample": { "kbps": 52_000 },
        "learned_limit": { "kbps": 44_000, "observed_at": "2026-10-17T20:00:00Z", "expires_at": null },
        "auto_budget_kbps": 35_000,
    });
    let read = state(json.clone());
    // The player reads it as the server wrote it: a time that is missing stays so.
    assert_eq!(serde_json::to_value(&read).unwrap()["probe"], json["probe"]);
    let sample = &serde_json::to_value(&read).unwrap()["playback_sample"];
    assert_eq!(*sample, json!({ "kbps": 52_000 }));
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
