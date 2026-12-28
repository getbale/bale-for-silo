//! Sessions that the server lost or ended.

use bale_core::player_session::ended::ServerEnd;

use super::bench::Bench;
use super::plans::{self, Delivery};
use crate::player_face::request::Request;
use crate::player_flow::errors::{SessionOver, Trouble};
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::Event;

fn lost() -> Trouble {
    Trouble {
        session: Some(SessionOver::Lost),
        ..Trouble::new("ApiException", 0x8013_1500_u32.cast_signed())
    }
}

fn ended() -> Trouble {
    Trouble {
        session: Some(SessionOver::Ended(ServerEnd::Administrator)),
        ..lost()
    }
}

#[test]
fn a_lost_session_gets_a_successor_at_its_place() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.end_session(None);
    bench.assert_order(&[
        "player: session lost source=progress; renewing at 10 paused=False",
        "ask abandon session-1",
        "BeginHeadStart",
        "film 1 close",
        "TitleChanged",
        "ask start 10",
        "ask attach session-2 10",
        "route 2 at 10",
        "film 2 play",
    ]);
    // The server has nothing to stop.
    bench.assert_never("ask stop");
    bench.assert_never("route 2 at 10 resumes");
}

#[test]
fn a_paused_film_stays_paused_in_its_new_session() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::Toggle("remote"));
    bench.end_session(None);
    bench.assert_order(&["player: session lost source=progress; renewing at 10 paused=True"]);
    bench.assert_order(&["route 2 at 10 paused", "player: opened"]);
    bench.assert_never("film 2 play");
}

#[test]
fn a_request_for_a_plan_finds_the_loss_too() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.fails("plan", lost());
    bench.ask(Request::SeekTo(900.0));
    bench.assert_order(&[
        "player: seek reanchor rejected",
        "player: session lost source=replan; renewing at 10 paused=False",
        "ask start 10",
    ]);
    bench.assert_never("player: seek type=");

    for make in [
        (|bench| bench.ask(Request::PickAudio(1))) as fn(&mut Bench),
        |bench| bench.hear(FilmNews::Broke),
    ] {
        let mut bench = Bench::playing(Delivery::Original);
        bench.fails("plan", lost());
        make(&mut bench);
        assert!(bench.did("player: session lost source=replan"));
        bench.assert_never("error");
    }
}

#[test]
fn a_report_of_the_place_finds_the_loss_too() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.fails("post", lost());
    bench.ask(Request::SeekTo(900.0));
    bench.assert_order(&[
        "player: seek completed",
        "player: session lost source=progress; renewing at 900 paused=False",
    ]);
}

#[test]
fn a_session_that_is_lost_again_at_once_is_not_renewed() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.end_session(None);
    bench.pass(60_000);
    bench.forget();
    bench.end_session(None);
    let line = "player: session lost again right after a renewal source=Progress; not renewing";
    bench.assert_order(&[line, "ask watch only"]);
    bench.assert_never("ask start");
    // The viewer's own Retry gives a new one.
    bench.hear(FilmNews::Broke);
    bench.hear(FilmNews::Broke);
    assert!(bench.did("error"));
    bench.ask(Request::Retry);
    bench.forget();
    bench.end_session(None);
    assert!(bench.did("ask start"));
}

#[test]
fn a_loss_without_a_picture_starts_as_before() {
    let mut bench = Bench::of(plans::title(Some(500.0)), plans::request());
    bench.hold("open").send(Event::Loaded);
    bench.end_session(None);
    // The start that runs ends first.
    bench.pass(1_000);
    bench.assert_never("player: session lost source");
    bench.let_go("open");
    bench.pass(100);
    assert!(bench.did("player: session lost source=progress; renewing at 493"));
    assert_eq!(
        bench.asked().iter().filter(|a| **a == "start 493").count(),
        2
    );
}

#[test]
fn a_journal_that_does_not_forget_a_session_keeps_nobody() {
    let mut bench = Bench::playing(Delivery::Original);
    let trouble = Trouble::new("IOException", 5);
    bench.fails("abandon", trouble);
    bench.end_session(None);
    bench.assert_order(&[
        "player: lost session journal type=IOException",
        "ask start 10",
    ]);
}

#[test]
fn a_renewal_can_be_left_at_every_step() {
    let go = |bench: &mut Bench| bench.end_session(None);
    let steps = ["abandon", "prepare", "read", "open", "attach"];
    for step in steps {
        for event in [|| Event::Back, || Event::LeaveScreen] {
            let mut bench = Bench::playing(Delivery::Original);
            bench.hold(step);
            go(&mut bench);
            assert!(bench.is_due(step), "{step}");
            bench.send(event());
            bench.let_go(step);
            bench.assert_never("error");
        }
    }
}

#[test]
fn a_server_that_ends_the_session_ends_the_visit() {
    for (end, reason, notice) in [
        (
            ServerEnd::Administrator,
            "administrator",
            "An administrator ended this playback session.",
        ),
        (
            ServerEnd::NoProgress,
            "no_progress",
            "Playback stopped because it stalled for too long.",
        ),
        (
            ServerEnd::PausedTimeout,
            "paused_timeout",
            "Playback stopped because it was paused for too long.",
        ),
        (
            ServerEnd::Unspecified,
            "unspecified",
            "This playback session ended. Start playing again.",
        ),
    ] {
        assert_eq!(end.name(), reason);
        let mut bench = Bench::playing(Delivery::Original);
        bench.end_session(Some(end));
        bench.assert_order(&[
            &format!("player: server ended the session reason={reason}; leaving"),
            &format!("Toast(\"{notice}\")"),
            "controls RecordReturn",
            "film 1 close",
            "LeaveWindow",
        ]);
        bench.assert_never("ask start");
        bench.assert_never("error");
    }
}

#[test]
fn whatever_asks_the_server_can_hear_that_it_ended_the_session() {
    for (kind, delivery, go) in [
        (
            "plan",
            Delivery::Remux,
            (|bench| bench.ask(Request::SeekTo(900.0))) as fn(&mut Bench),
        ),
        ("plan", Delivery::Original, |bench| {
            bench.ask(Request::PickAudio(1));
        }),
        ("plan", Delivery::Original, |bench| {
            bench.hear(FilmNews::Broke);
        }),
        ("post", Delivery::Original, |bench| {
            bench.ask(Request::SeekTo(900.0));
        }),
    ] {
        let mut bench = Bench::playing(delivery);
        bench.fails(kind, ended());
        go(&mut bench);
        bench.assert_order(&["player: server ended the session", "LeaveWindow"]);
        bench.assert_never("error");
    }
}
