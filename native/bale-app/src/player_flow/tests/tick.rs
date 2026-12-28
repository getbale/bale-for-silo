//! What happens every 100 ms, and what the controls and the subtitles hear of the film.

use std::collections::VecDeque;

use super::bench::Bench;
use super::plans::Delivery;
use crate::player_face::facts::{Facts, Media};
use crate::player_face::request::Request;
use crate::player_flow::debug::Hang;
use crate::player_flow::films::{FilmNews, Reads};
use crate::player_flow::order::Event;

fn flag(bench: &Bench, flag: u32) -> bool {
    bench.world.facts.expect("facts").flags & flag != 0
}

#[test]
fn the_controls_are_asked_first() {
    let mut bench = Bench::default();
    bench.world.hang = Some(Hang::Ready);
    bench.send(Event::Loaded);
    bench.pass(44_950);
    let wishes = VecDeque::from([vec![Request::Log("the controls".to_owned())]]);
    bench.world.controls_ask.insert("Tick", wishes);
    bench.forget();
    bench.pass(50);
    bench.assert_order(&["the controls", "player: start budget ran out"]);
}

#[test]
fn the_place_goes_to_the_reporter_every_second() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.pass(5_000);
    let noted: Vec<_> = bench
        .world
        .trace
        .iter()
        .filter(|t| t.starts_with("note"))
        .collect();
    assert_eq!(
        noted,
        [
            "note 10.1",
            "note 11.1",
            "note 12.1",
            "note 13.1",
            "note 14.1"
        ]
    );
}

#[test]
fn no_place_is_told_during_a_seek_or_without_a_film() {
    let mut bench = Bench::playing(Delivery::Remux);
    bench.hold("open").ask(Request::SeekTo(900.0));
    bench.pass(5_000);
    bench.assert_never("note");
    bench.let_go("open");
    bench.hold("plan").hear(FilmNews::Broke);
    bench.forget();
    bench.pass(5_000);
    bench.assert_never("note");
}

#[test]
fn the_controls_know_what_the_film_does() {
    let mut bench = Bench::default();
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    bench.pass(100);
    assert!(flag(&bench, Facts::LOADING | Facts::WAITS));
    assert!(!flag(&bench, Facts::CAN_SEEK));
    assert!(!flag(&bench, Facts::STARTED));

    let mut bench = Bench::playing(Delivery::Original);
    bench.pass(100);
    for is_so in [
        Facts::RUNNING,
        Facts::ACTIVE,
        Facts::HAS_ATTEMPT,
        Facts::CAN_SEEK,
        Facts::STARTED,
        Facts::IS_SHOWN,
    ] {
        assert!(flag(&bench, is_so), "{is_so:b}");
    }
    for never in [
        Facts::LEAVING,
        Facts::ERROR,
        Facts::WAITS,
        Facts::STARTING,
        Facts::ENDED,
    ] {
        assert!(!flag(&bench, never), "{never:b}");
    }
    let facts = bench.world.facts.expect("facts");
    assert_eq!((facts.position, facts.duration), (10.1, 3_600.0));
    assert!(facts.skip_target.is_nan());

    bench.hold("film seek").ask(Request::SeekTo(900.0));
    bench.pass(100);
    assert_eq!(bench.world.facts.expect("facts").skip_target, 900.0);
    assert!(flag(&bench, Facts::SEEKING));
    assert!(flag(&bench, Facts::SKIPPING));
}

#[test]
fn a_film_that_waits_for_its_bytes_shows_that_it_waits() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.film().now.media = Media::Buffering;
    bench.hear(FilmNews::Runs);
    bench.pass(100);
    assert!(flag(&bench, Facts::WAITS));
    assert!(!flag(&bench, Facts::RUNNING));
    bench.film().now.media = Media::Playing;
    bench.hear(FilmNews::Runs);
    bench.pass(100);
    assert!(!flag(&bench, Facts::WAITS));
}

#[test]
fn the_subtitles_hear_the_films_clock_once_it_moves() {
    let mut bench = Bench::delivering(Delivery::Remux);
    bench.hold("open").send(Event::Loaded);
    bench.pass(100);
    let moment = bench.world.moment.expect("a moment");
    assert_eq!((moment.mount, moment.is_playing), (1, false));
    bench.let_go("open");
    bench.pass(2_000);
    let moment = bench.world.moment.expect("a moment");
    assert!(moment.is_playing);
    assert_eq!(moment.position, 2.0);
    bench.ask(Request::SeekTo(901.0));
    bench.pass(100);
    let moment = bench.world.moment.expect("a moment");
    assert_eq!((moment.mount, moment.timeline_offset), (2, 900.0));
}

/// A film whose last read failed still runs its clock, which is no place of the film any more.
#[test]
fn a_place_past_a_failed_read_goes_to_nobody() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.film().reads = Reads {
        has_given_up: true,
        ..Reads::default()
    };
    bench.pass(3_000);
    bench.assert_never("note 11");
    bench.assert_never("note 13");
}
