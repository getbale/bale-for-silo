//! The error in the place of the film.

use super::bench::Bench;
use super::plans::Delivery;
use crate::player_face::facts::Facts;
use crate::player_face::request::Request;
use crate::player_flow::errors::Trouble;
use crate::player_flow::films::FilmNews;
use crate::player_flow::order::Event;

const FAILED: &str = "error Playback failed. Please try again.";

/// The film failed, and there is no other plan.
fn fails(bench: &mut Bench) {
    bench.fails("plan", Trouble::new("IOException", 5));
    bench.hear(FilmNews::Broke);
}

#[test]
fn an_error_ends_the_attempt_and_lets_the_display_sleep() {
    let mut bench = Bench::playing(Delivery::Original);
    fails(&mut bench);
    bench.assert_order(&[
        "player: replan type=IOException",
        "ask stop session-1 10",
        "display off",
        FAILED,
    ]);
    bench.pass(100);
    let flags = bench.world.facts.expect("facts").flags;
    assert_eq!(flags & Facts::ERROR, Facts::ERROR);
    assert_eq!(flags & Facts::FAILED, Facts::FAILED);
    // The visit goes on: its memory and its clock stay.
    bench.assert_never("end resources");
    bench.assert_never("clock off");
}

#[test]
fn an_error_waits_until_the_sign_of_a_wait_is_gone() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.shows_wait = true;
    fails(&mut bench);
    bench.pass(400);
    bench.assert_order(&["ask stop session-1", "display off"]);
    bench.assert_never("error");
    bench.world.shows_wait = false;
    bench.pass(50);
    assert!(bench.did(FAILED));
}

#[test]
fn an_error_that_waits_can_be_left() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.shows_wait = true;
    fails(&mut bench);
    bench.pass(200);
    bench.send(Event::Back);
    bench.pass(200);
    bench.assert_never("error");
    assert!(bench.did("LeaveWindow"));
}

/// A start can fail while the page still fades in.
#[test]
fn an_error_waits_for_its_room() {
    let mut bench = Bench::default();
    bench.fails("claims", Trouble::new("IOException", 5));
    bench.hold("settled").send(Event::Loaded);
    bench.pass(500);
    bench.assert_never("error");
    bench.let_go("settled");
    assert!(bench.did("error Failed to start playback: Please try again."));
}

#[test]
fn retry_takes_the_errors_place() {
    let mut bench = Bench::playing(Delivery::Original);
    fails(&mut bench);
    bench.forget();
    bench.ask(Request::Retry);
    bench.assert_order(&[
        "HideError",
        "display on",
        "ask start 10",
        "film 2 open",
        "film 2 play",
    ]);
}
