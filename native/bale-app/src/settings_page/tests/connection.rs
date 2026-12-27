//! The learned limit and the speed test.

use bale_core::connection_settings::ConnectionSpeedNoticeKind;
use bale_core::viewer_settings::AskMode;

use super::*;
use crate::host::{Connection, SpeedNotice};

/// 2026-12-26, 12:00.
const NOW: i64 = 1_798_286_400;

/// A server that measures the speed, and has measured 48 Mbps three minutes ago.
fn measured() -> Connection {
    let ticks = (NOW - 180) * 10_000_000 + 621_355_968_000_000_000;
    let connection = json!({
        "state": {
            "probe": { "kbps": 48_000, "lower_bound": false, "measured_at_ticks": ticks, "transport": "wifi" },
            "playback_sample": null, "learned_limit": null, "auto_budget_kbps": 35_000
        },
        "offered": true, "metered": false, "is_testing": false
    });
    serde_json::from_value(connection).unwrap()
}

fn limited() -> Connection {
    let mut connection = measured();
    let limit = json!({ "kbps": 44_000, "observed_month": 10, "observed_day": 17 });
    let state = connection.state.as_mut().unwrap();
    state.learned_limit = serde_json::from_value(limit).unwrap();
    connection
}

fn open_on(connection: Connection) -> Visit {
    let mut visit = page_of(Library::new());
    visit.page.clock(NOW);
    enter(
        &mut visit,
        OnThisXbox {
            connection,
            ..xbox()
        },
    );
    visit
}

/// The lines above VIDEO.
fn lines(visit: &Visit) -> Vec<String> {
    let lines = visit.screen.lines("Playback").into_iter();
    lines.take_while(|line| line != "# VIDEO").collect()
}

const QUALITY: [&str; 2] = ["# QUALITY", "Buffering quality: Automatically ›"];
const LIMIT: &str = "Reset learned connection speed: Limited to 44 Mbps after buffering on Oct 17";
const MEASURED: &str = "> 48 Mbps · measured 3 minutes ago on Wi-Fi";
const BUDGET: &str = "> Auto plays videos up to 35 Mbps without converting them.";

#[test]
fn a_measured_connection() {
    let visit = open_on(measured());
    let speed = ["# CONNECTION", "Test speed: ", MEASURED, BUDGET];
    assert_eq!(lines(&visit), [&QUALITY[..], &speed].concat());
}

#[test]
fn a_metered_connection_is_not_tested() {
    let mut visit = open_on(Connection {
        metered: true,
        ..measured()
    });
    let skipped = "Test speed: Speed tests are skipped on metered networks.";
    let speed = ["# CONNECTION", skipped];
    assert_eq!(lines(&visit), [&QUALITY[..], &speed].concat());
    let asked = visit.asked.len();
    visit.select("Playback", "Test speed");
    assert_eq!(visit.asked.len(), asked);
}

#[test]
fn before_the_connection_is_read() {
    let visit = open_on(Connection {
        state: None,
        ..measured()
    });
    let speed = ["# CONNECTION", "Test speed: ", "> Not measured yet"];
    assert_eq!(lines(&visit), [&QUALITY[..], &speed].concat());
}

#[test]
fn the_limit_counts_unless_quality_is_never_lowered() {
    let visit = open_on(limited());
    assert_eq!(lines(&visit)[2], LIMIT);
    let mut visit = open_on(limited());
    visit.select("Playback", "Buffering quality");
    visit.choose_option("Never");
    assert!(!lines(&visit).contains(&LIMIT.to_owned()));
    assert!(!lines(&visit).contains(&BUDGET.to_owned()));
}

#[test]
fn a_mode_this_xbox_remembers_counts_before_the_read() {
    let open = |library: Library| {
        let mut visit = page_of(library);
        visit.is_slow = true;
        let buffering_quality_mode = Some(AskMode::Never);
        enter(
            &mut visit,
            OnThisXbox {
                buffering_quality_mode,
                ..xbox()
            },
        );
        visit
    };
    let mut visit = open(Library::new());
    assert_eq!(value(&visit, "Playback", "Buffering quality"), "Never");
    visit.answer();
    let mode = value(&visit, "Playback", "Buffering quality");
    assert_eq!(mode, "Automatically");
    let kept = |value: &str| Request::SaveSetting {
        setting: Setting::BufferingQualityMode,
        value: Some(value.to_owned()),
    };
    assert_eq!(visit.asked.last(), Some(&kept("always")));
    // Not once more for the same mode.
    let asked = visit.asked.len();
    visit.is_slow = false;
    visit.select("Playback", "Skip credits");
    visit.choose_option("On");
    assert_eq!(visit.asked.len(), asked);

    let mut old = Library::new();
    old.lacks = vec!["buffering_quality_mode", "next_up_enabled"];
    let mut visit = open(old);
    visit.answer();
    assert_eq!(lines(&visit), ["> Not measured yet"]);
}

#[test]
fn a_speed_test() {
    let mut visit = open_on(measured());
    visit.select("Playback", "Test speed");
    assert_eq!(visit.asked.last(), Some(&Request::TestSpeed));
    assert_eq!(visit.screen.results("Playback")[0], "Testing…");
    let asked = visit.asked.len();
    visit.key(Action::Select);
    assert_eq!(visit.asked.len(), asked);
    assert_eq!(visit.on(), "Test speed");

    visit.told(Told::Connection(Box::new(measured())));
    visit.told(Told::SpeedTested { notice: None });
    assert_eq!(visit.screen.results("Playback")[0], MEASURED[2..]);
    visit.key(Action::Select);
    assert_eq!(visit.asked.last(), Some(&Request::TestSpeed));
}

#[test]
fn a_test_without_a_result_says_why() {
    let mut visit = open_on(measured());
    visit.select("Playback", "Test speed");
    let mut said = |kind, retry_after_ms| {
        let notice = SpeedNotice {
            kind,
            retry_after_ms,
        };
        visit.told(Told::SpeedTested {
            notice: Some(notice),
        });
        visit.screen.results("Playback")[1].clone()
    };
    let failed = said(ConnectionSpeedNoticeKind::Failed, None);
    assert_eq!(failed, "Couldn’t measure the connection speed. Try again.");
    let playing = said(ConnectionSpeedNoticeKind::StopPlayback, None);
    assert_eq!(playing, "Stop playback before testing, then try again.");
    let not_saved = said(ConnectionSpeedNoticeKind::NotSaved, None);
    assert_eq!(not_saved, "Couldn’t save the speed test. Try again.");
    let busy = said(ConnectionSpeedNoticeKind::TryAgain, Some(1500));
    assert_eq!(busy, "Try again in 2 seconds");

    // The next test takes it away.
    visit.key(Action::Select);
    let results = visit.screen.results("Playback");
    assert_eq!(results, ["Testing…", &MEASURED[2..], &BUDGET[2..]]);
}

#[test]
fn a_clock_runs_while_playback_shows() {
    let mut visit = open_on(measured());
    assert!(visit.waits.is_empty());
    visit.go_to("Playback", "Test speed");
    let busy = SpeedNotice {
        kind: ConnectionSpeedNoticeKind::TryAgain,
        retry_after_ms: Some(2000),
    };
    visit.told(Told::SpeedTested { notice: Some(busy) });
    let mut after = |seconds| {
        visit.page.clock(NOW + seconds);
        visit.time_up();
        assert_eq!(visit.waits.len(), 1);
        visit.screen.results("Playback")
    };
    assert_eq!(after(1)[1], "Try again in 1 second");
    assert_eq!(after(2), [&MEASURED[2..], &BUDGET[2..]]);
    let minute_later = "48 Mbps · measured 4 minutes ago on Wi-Fi";
    assert_eq!(after(60)[0], minute_later);

    visit.go_to("Audio", "Audio language");
    let drawings = visit.screen.drawings;
    visit.page.clock(NOW + 600);
    visit.time_up();
    assert!(visit.waits.is_empty());
    assert!(visit.screen.drawings <= drawings + 1);
}

#[test]
fn a_reset_of_the_learned_limit() {
    let mut visit = open_on(limited());
    visit.select("Playback", "Reset learned connection speed");
    assert_eq!(visit.asked.last(), Some(&Request::ResetLearnedLimit));
    assert_eq!(visit.on(), "Buffering quality, Automatically");
    // Another one waits for both steps.
    let again = |visit: &mut Visit| {
        let asked = |visit: &Visit| {
            let asked = visit.asked.iter();
            asked
                .filter(|asked| **asked == Request::ResetLearnedLimit)
                .count()
        };
        let before = asked(visit);
        visit.select("Playback", "Reset learned connection speed");
        asked(visit) > before
    };
    assert!(!again(&mut visit));
    visit.told(Told::Connection(Box::new(limited())));
    assert!(!again(&mut visit));
    visit.told(Told::LearnedLimitReset { is_done: true });
    assert_eq!(visit.asked.last(), Some(&Request::ReadConnection));
    let cleared = "Learned connection speed cleared.";
    assert_eq!(visit.screen.results("Playback")[0], cleared);
    assert!(!again(&mut visit));
    // Focus was on the row, which goes now.
    visit.told(Told::Connection(Box::new(measured())));
    assert!(!lines(&visit).contains(&LIMIT.to_owned()));
    assert_eq!(visit.on(), "Buffering quality, Automatically");
    assert_eq!(visit.screen.results("Playback")[0], cleared);
}

#[test]
fn a_reset_that_fails_can_be_tried_again() {
    let mut visit = open_on(limited());
    visit.select("Playback", "Reset learned connection speed");
    visit.told(Told::LearnedLimitReset { is_done: false });
    let failed = "Couldn’t reset the limit. Try again.";
    assert_eq!(visit.screen.results("Playback")[0], failed);
    visit.select("Playback", "Reset learned connection speed");
    assert_eq!(visit.asked.last(), Some(&Request::ResetLearnedLimit));
}

#[test]
fn focus_leaves_the_limit_for_the_row_there_is() {
    let on = |offered| {
        let mut library = Library::new();
        library.lacks = vec!["buffering_quality_mode", "next_up_enabled"];
        let connection = Connection {
            offered,
            ..limited()
        };
        let xbox = OnThisXbox {
            connection,
            ..xbox()
        };
        let mut visit = open_with(library, xbox);
        visit.select("Playback", "Reset learned connection speed");
        visit.on().to_owned()
    };
    assert_eq!(on(true), "Test speed");
    assert_eq!(on(false), "Next episode, Profile setting · Auto-play");
}
