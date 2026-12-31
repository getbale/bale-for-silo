//! A film that a lost connection stopped, and the server that answers again.

use serde_json::json;

use super::bench::{Bench, Says};
use super::plans::{Delivery, unavailable};
use crate::failure_text::refused;
use crate::player_face::request::Request;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::{FilmNews, ForwardReads, Reads};
use crate::player_flow::order::Event;

const FAILED: &str = "error Playback failed. Please try again.";
const UNREACHABLE: &str = "error Can't reach server — check your connection.";
const ASKS: &str = "ask whether the server is there";
const GOES_ON: &str = "player: the server answers again; the film goes on";
const MINUTE: i64 = 60_000;

fn offline() -> Trouble {
    Trouble {
        is_network: true,
        can_pass: true,
        ..Trouble::new("HttpRequestException", 0x8013_1500_u32.cast_signed())
    }
}

/// The film failed, and the server can't be asked for another plan.
fn loses_its_connection(bench: &mut Bench) {
    bench.fails("plan", offline());
    bench.hear(FilmNews::Broke);
}

fn starts(bench: &Bench) -> usize {
    let asked = bench.asked().into_iter();
    asked.filter(|asked| asked.starts_with("start")).count()
}

#[test]
fn a_film_goes_on_where_it_stopped_once_the_server_is_back() {
    let mut bench = Bench::playing(Delivery::Original);
    loses_its_connection(&mut bench);
    bench.assert_order(&[ASKS, FAILED]);
    bench.pass(4 * MINUTE);
    assert_eq!(starts(&bench), 0);
    bench.forget();
    bench.send(Event::ServerBack);
    bench.assert_order(&[
        GOES_ON,
        "HideError",
        "display on",
        "ask start 10",
        "film 2 play",
    ]);
}

#[test]
fn a_film_that_was_paused_goes_on_paused() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::Toggle("remote"));
    loses_its_connection(&mut bench);
    bench.send(Event::ServerBack);
    bench.pass(500);
    assert!(bench.did("film 2 open"));
    bench.assert_never("film 2 play");
}

#[test]
fn a_start_that_did_not_reach_the_server_is_made_again() {
    for trouble in [offline(), Trouble::cancelled()] {
        let mut bench = Bench::default();
        bench.fails("start", trouble);
        bench.send(Event::Loaded);
        bench.assert_order(&[ASKS, UNREACHABLE]);
        bench.forget();
        bench.send(Event::ServerBack);
        bench.assert_order(&[GOES_ON, "ask start", "player: opened"]);
    }
}

/// A server that restarts behind its proxy says so for a while. What it refuses is another matter.
#[test]
fn a_server_that_cannot_answer_at_the_moment_counts_as_gone() {
    for (status, goes_on) in [(502, true), (503, true), (403, false), (404, false)] {
        let mut bench = Bench::playing(Delivery::Original);
        bench.fails("plan", refused(status, None, None).into());
        bench.hear(FilmNews::Broke);
        bench.send(Event::ServerBack);
        assert_eq!(bench.did(GOES_ON), goes_on, "{status}");
        assert_eq!(starts(&bench), usize::from(goes_on), "{status}");
    }
}

/// The server itself was there, and had no other way for the film: what failed is still the connection.
#[test]
fn a_server_without_another_plan_does_not_hide_the_lost_connection() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.says("plan", Says::OtherRoute);
    bench.says("plan", Says::Decides(unavailable("No other way.")));
    bench.film().reads = Reads {
        forward: Some(ForwardReads {
            has_broken: true,
            ..ForwardReads::default()
        }),
        ..Reads::default()
    };
    bench.hear(FilmNews::Broke);
    bench.assert_order(&[
        "player: progressive reconnect reason=transport count=1",
        ASKS,
        FAILED,
    ]);
    bench.forget();
    bench.send(Event::ServerBack);
    bench.assert_order(&[GOES_ON, "ask start 10", "film 2 play"]);
}

/// Nobody may be in the room any more.
#[test]
fn a_server_that_is_back_too_late_leaves_the_error() {
    let mut bench = Bench::playing(Delivery::Original);
    loses_its_connection(&mut bench);
    bench.pass(5 * MINUTE + 1_000);
    bench.send(Event::ServerBack);
    assert_eq!(starts(&bench), 0);
    bench.ask(Request::Retry);
    assert!(bench.did("ask start 10"));
}

/// The server was there all along, or is back while the error's way is still under way.
#[test]
fn a_server_that_is_back_before_the_error_shows_spares_it() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("stop");
    loses_its_connection(&mut bench);
    assert!(bench.did(ASKS));
    bench.send(Event::ServerBack);
    bench.let_go("stop");
    bench.pass(200);
    bench.assert_order(&[GOES_ON, "ask start 10", "film 2 play"]);
    bench.assert_never(FAILED);
}

#[test]
fn any_other_error_waits_for_retry() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.says("plan", Says::Decides(unavailable("Too many streams.")));
    bench.hear(FilmNews::Broke);
    bench.assert_never(ASKS);
    bench.send(Event::ServerBack);
    assert_eq!(starts(&bench), 0);

    let mut bench = Bench::default();
    bench.offer.plan = json!({ "stream": { "url": "https://elsewhere.test/film" } });
    bench.send(Event::Loaded);
    bench.assert_never(ASKS);

    let mut bench = Bench::default();
    bench.fails("start", Trouble::impossible("No."));
    bench.send(Event::Loaded);
    bench.forget();
    bench.send(Event::ServerBack);
    assert_eq!(starts(&bench), 0);
}

#[test]
fn a_film_that_plays_does_not_mind_a_server_that_is_back() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.send(Event::ServerBack);
    bench.pass(1_000);
    assert!(bench.asked().is_empty(), "{:?}", bench.asked());
}

#[test]
fn a_film_that_keeps_failing_comes_to_rest() {
    let mut bench = Bench::playing(Delivery::Original);
    loses_its_connection(&mut bench);
    for _ in 0..3 {
        bench.fails("start", offline());
    }
    for _ in 0..5 {
        bench.send(Event::ServerBack);
        bench.pass(20_000);
    }
    assert_eq!(starts(&bench), 3);
    // The viewer's own Retry begins to count anew.
    bench.fails("start", offline());
    bench.ask(Request::Retry);
    bench.send(Event::ServerBack);
    bench.pass(1_000);
    assert_eq!(starts(&bench), 5);
    assert!(bench.did("film 2 play"));
}

/// The five minutes and the tries belong to one place of the film.
#[test]
fn a_film_that_has_moved_on_may_lose_its_connection_again() {
    let mut bench = Bench::playing(Delivery::Original);
    for _ in 0..5 {
        loses_its_connection(&mut bench);
        assert!(bench.did(FAILED));
        bench.forget();
        bench.send(Event::ServerBack);
        assert!(bench.did(GOES_ON));
        bench.pass(3 * MINUTE);
        bench.forget();
    }
}

/// The film's reader gave up after its own long wait, twice, while the server itself answers.
#[test]
fn a_reader_that_gives_up_again_lost_its_connection() {
    let mut bench = Bench::playing(Delivery::Original);
    for _ in 0..3 {
        bench.film().reads = Reads {
            has_given_up: true,
            ..Reads::default()
        };
        bench.hear(FilmNews::Ended);
        bench.pass(500);
    }
    bench.assert_order(&[
        "player: range stream gave up",
        "ask plan failure",
        ASKS,
        FAILED,
    ]);
    bench.forget();
    bench.send(Event::ServerBack);
    assert!(bench.did(GOES_ON));
}

#[test]
fn a_film_that_goes_on_can_be_left_at_every_step() {
    let steps = ["prepare", "claims", "start", "attach", "read", "open"];
    let make = || {
        let mut bench = Bench::playing(Delivery::Original);
        loses_its_connection(&mut bench);
        bench
    };
    Bench::leave_at_every_step(&steps, make, |bench| bench.send(Event::ServerBack));
}
