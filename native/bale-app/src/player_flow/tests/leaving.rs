//! Back, the window's other pages, and the viewer who leaves the app.

use super::bench::{Bench, Says};
use super::plans::Delivery;
use crate::player_face::request::Request;
use crate::player_flow::errors::Trouble;
use crate::player_flow::order::{Answer, Event, Leave};

const RETURN: Event = Event::Resume {
    is_in_background: false,
};

#[test]
fn a_visit_ends_in_this_order() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.send(Event::Back);
    let lines: Vec<_> = (bench.world.trace.iter().map(String::as_str))
        .filter(|line| !line.starts_with("subtitles Clock"))
        .collect();
    assert_whole(&lines);
}

/// The whole of it, so that nothing moves unseen.
#[track_caller]
fn assert_whole(lines: &[&str]) {
    let wanted = [
        "controls Back",
        "controls RecordReturn",
        "CloseControls",
        "media ends",
        "film 1 pause",
        "clock off",
        "subtitles DropLayer",
        // The pipeline is free.
        "subtitles DropLayer",
        "film 1 pause",
        "player: plan summary",
        "ask summary",
        "HideVersionNotice",
        "subtitles CloseMount",
        "film 1 close",
        "ask restore",
        "player: stop",
        "call off",
        "ask stop session-1 10",
        "TitleChanged",
        "forget play",
        "HideVersionNotice",
        "EndAttempt(1)",
        "FreePlaybackMemory",
        "CloseSubtitles",
        "ask restore",
        "display off",
        "end gc",
        "end resources",
        "release idle",
        "LeaveWindow",
    ];
    let short: Vec<_> = lines.iter().map(|line| line.to_string()).collect();
    assert_eq!(lines.len(), wanted.len(), "{short:#?}");
    for (line, wanted) in lines.iter().zip(wanted) {
        assert!(
            line.starts_with(wanted),
            "{line} is not {wanted}: {short:#?}"
        );
    }
}

#[test]
fn back_is_the_controls_first() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.controls_take = true;
    bench.send(Event::Back);
    bench.assert_never("film 1 close");
    bench.world.controls_take = false;
    bench.send(Event::Back);
    assert!(bench.did("LeaveWindow"));
    // Nothing of it happens twice.
    bench.forget();
    bench.send(Event::Back);
    bench.send(Event::LeaveScreen);
    assert_eq!(bench.world.trace, Vec::<String>::new());
}

#[test]
fn back_leaves_the_error_screen() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.fails("plan", Trouble::new("IOException", 5));
    bench.hear(crate::player_flow::films::FilmNews::Broke);
    bench.assert_order(&["error Playback failed. Please try again."]);
    bench.forget();
    bench.send(Event::Back);
    bench.assert_order(&["HideError", "CloseControls", "release idle", "LeaveWindow"]);
    bench.assert_never("ask stop");
}

#[test]
fn back_before_the_page_is_loaded_leaves_too() {
    let mut bench = Bench::default();
    bench.send(Event::Back);
    assert!(bench.did("LeaveWindow"));
    bench.send(Event::Loaded);
    bench.assert_never("ask start");
}

#[test]
fn the_page_behind_comes_back_whatever_fails() {
    let mut bench = Bench::playing(Delivery::Original);
    let trouble = Trouble::new("IOException", 0x8007_0002_u32.cast_signed());
    bench.fails("stop", trouble.clone());
    bench.fails("restore", trouble);
    bench.send(Event::Back);
    bench.assert_order(&[
        "player: stop type=IOException hr=0x80070002",
        "TitleChanged",
        "end resources",
        "LeaveWindow",
    ]);
}

#[test]
fn a_server_that_does_not_answer_holds_the_end_for_four_seconds() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("stop").send(Event::Back);
    bench.pass(3_900);
    bench.assert_never("LeaveWindow");
    bench.pass(100);
    bench.assert_order(&["player: stop type=", "TitleChanged", "LeaveWindow"]);
    // Whatever becomes of the stop, nobody hears of it any more.
    bench.forget();
    bench.let_go("stop");
    bench.assert_never("player: stop");
}

#[test]
fn a_film_that_does_not_close_holds_the_end_for_five_seconds() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("close").send(Event::Back);
    bench.pass(4_900);
    bench.assert_order(&["ask stop session-1", "end gc"]);
    bench.assert_never("release idle");
    bench.pass(100);
    bench.assert_order(&[
        "player: previous mount still closing after 5000 ms; continuing (shutdown)",
        "end resources",
        "release idle",
        "LeaveWindow",
    ]);
}

#[test]
fn a_viewer_who_leaves_the_app_ends_the_viewing() {
    for (leave, says) in [(Leave::Suspended, true), (Leave::Background(7), false)] {
        let mut bench = Bench::playing(Delivery::Original);
        bench.send(Event::Suspend(leave));
        assert_eq!(bench.did("player: suspending"), says);
        bench.assert_order(&[
            "controls RecordReturn",
            "film 1 close",
            "ask stop session-1 10",
            "release idle",
            &format!("finish leave {leave:?}"),
        ]);
        bench.assert_never("LeaveWindow");
        bench.forget();
        bench.send(RETURN);
        bench.assert_order(&["player: closed after the app was left", "LeaveWindow"]);
        bench.assert_never("ask start");
    }
}

/// The app goes to the background first, and is suspended after that.
#[test]
fn each_way_of_leaving_the_app_is_answered_once_the_film_has_stopped() {
    let mut bench = Bench::playing(Delivery::Original);
    bench
        .hold("stop")
        .send(Event::Suspend(Leave::Background(7)));
    bench.send(Event::Suspend(Leave::Suspended));
    bench.send(RETURN);
    bench.assert_never("finish leave");
    bench.let_go("stop");
    bench.assert_order(&[
        "finish leave Background(7)",
        "finish leave Suspended",
        "player: closed after the app was left",
        "LeaveWindow",
    ]);
    let records = bench
        .world
        .trace
        .iter()
        .filter(|t| *t == "controls RecordReturn");
    assert_eq!(records.count(), 1);
}

#[test]
fn a_player_that_comes_back_into_the_background_stays() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.send(Event::Suspend(Leave::Suspended));
    bench.send(Event::Resume {
        is_in_background: true,
    });
    bench.assert_never("LeaveWindow");
    bench.send(RETURN);
    assert!(bench.did("LeaveWindow"));
}

#[test]
fn a_return_without_having_left_changes_nothing() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.send(RETURN);
    bench.pass(1_000);
    bench.assert_never("LeaveWindow");
    bench.assert_never("film 1 close");
}

#[test]
fn leaving_the_app_during_back_waits_for_the_same_end() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("stop").send(Event::Back);
    bench.send(Event::Suspend(Leave::Suspended));
    bench.let_go("stop");
    bench.assert_order(&["release idle", "LeaveWindow", "finish leave Suspended"]);
    let stops = bench
        .asked()
        .iter()
        .filter(|a| a.starts_with("stop"))
        .count();
    assert_eq!(stops, 1);
}

#[test]
fn a_player_whose_page_went_brings_no_page_back() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.send(Event::LeaveScreen);
    bench.assert_order(&["film 1 close", "ask stop session-1", "release idle"]);
    bench.assert_never("LeaveWindow");
    bench.assert_never("controls RecordReturn");
}

#[test]
fn an_end_waits_for_the_flow_that_has_the_film() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("plan").ask(Request::PickAudio(1));
    bench.send(Event::Back);
    // What it asked for is called off at once, so that it lets go.
    bench.assert_order(&["call off", "film 1 close", "LeaveWindow"]);
    bench.says("plan", Says::Answer(Answer::Done));
    bench.let_go("plan");
    bench.assert_never("take plan");
}
