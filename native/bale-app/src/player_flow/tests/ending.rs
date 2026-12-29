//! The end of a film, and the next episode.

use std::collections::VecDeque;

use super::bench::Bench;
use super::plans::{self, Delivery};
use crate::host::PlayedSeries;
use crate::player_face::facts::Media;
use crate::player_face::request::{NextPlay, Request};
use crate::player_flow::films::{FilmNews, ForwardReads, Reads};
use crate::player_flow::order::{Event, Leave};

fn next() -> Request {
    Request::PlayNext(Box::new(NextPlay {
        title: plans::title(None),
        launch: plans::launch(),
        episode_number_end: None,
        played: Some(PlayedSeries {
            series_id: "show".to_owned(),
            episode_id: "e2".to_owned(),
            season: Some(1),
            finished: None,
        }),
    }))
}

#[test]
fn a_film_that_ends_goes_back_to_the_page_behind() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hear(FilmNews::Ended);
    bench.assert_order(&[
        "player: plan summary",
        "controls FilmEnds",
        "controls RecordReturn",
        "film 1 close",
        "ask stop session-1",
        "LeaveWindow",
    ]);
    bench.pass(1_000);
    assert!(bench.has_ended());
}

#[test]
fn the_controls_can_go_on_from_the_end() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.controls_take = true;
    bench.hear(FilmNews::Ended);
    bench.pass(30_000);
    bench.assert_never("controls RecordReturn");
    bench.assert_never("film 1 close");
    bench.assert_never("LeaveWindow");
}

#[test]
fn a_skip_to_the_end_ends_the_film_where_it_is() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.controls_take = true;
    bench.ask(Request::EndAt(plans::LENGTH));
    bench.assert_order(&[
        "film 1 pause",
        "ask post 3600 paused",
        "player: plan summary",
    ]);
    bench.assert_never("film 1 seek");
    // From then on every place that is read is the end.
    bench.pass(1_000);
    assert!(bench.did("note 3600"));
    bench.send(Event::Back);
    bench.world.controls_take = false;
    bench.send(Event::Back);
    assert!(bench.did("ask stop session-1 3600"));
}

#[test]
fn a_skip_to_the_end_drops_the_seek_that_waits() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("film seek").ask(Request::SeekTo(900.0));
    bench.ask(Request::SeekTo(1_800.0));
    bench.ask(Request::EndAt(plans::LENGTH));
    bench.let_go("film seek");
    bench.pass(1_000);
    bench.assert_never("film 1 seek 1800");
    assert_eq!(bench.film().now.media, Media::Paused);
}

#[test]
fn there_is_no_end_without_a_picture() {
    let mut bench = Bench::default();
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    bench.ask(Request::EndAt(plans::LENGTH));
    bench.assert_never("ask post 3600");
}

#[test]
fn nothing_behind_the_place_is_the_films_end() {
    let empty = Reads {
        forward: Some(ForwardReads {
            is_complete: true,
            has_no_media: true,
            ..ForwardReads::default()
        }),
        ..Reads::default()
    };
    // Its own end needs no words.
    for (news, comes) in [(FilmNews::Broke, true), (FilmNews::Ended, false)] {
        let mut bench = Bench::delivering(Delivery::Hls);
        bench.world.obeys = false;
        bench.send(Event::Loaded);
        bench.film().reads = empty;
        bench.hear(news);
        let line = "player: HLS mount opened past the media's end (no media to the playlist's end); ending playback";
        assert_eq!(bench.did(line), comes);
        bench.assert_order(&["controls FilmEnds", "LeaveWindow"]);
        bench.assert_never("error");
        bench.assert_never("player: failed");
        bench.assert_never("ask plan");
    }
}

#[test]
fn the_next_episode_takes_the_place_of_this_player() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.controls_take = true;
    bench.hear(FilmNews::Ended);
    // The card asks for what every start needs as soon as it is there.
    bench.ask(Request::BeginStart);
    bench.ask(next());
    bench.assert_order(&[
        "BeginNextHeadStart(",
        "film 1 close",
        "ask stop session-1",
        "release idle",
        "next film Some(",
    ]);
    bench.assert_never("LeaveWindow");
    // The page behind hears nothing before the last episode ends.
    bench.assert_never("controls RecordReturn");
}

#[test]
fn an_episode_follows_without_a_head_start_too() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(next());
    assert!(bench.did("next film None"));
}

#[test]
fn no_next_episode_follows_once_the_app_or_the_screen_was_left() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.send(Event::Suspend(Leave::Suspended));
    bench.ask(next());
    bench.assert_never("next film");
    bench.send(Event::Resume {
        is_in_background: false,
    });
    assert!(bench.did("LeaveWindow"));

    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("stop").ask(next());
    bench.send(Event::LeaveScreen);
    bench.let_go("stop");
    bench.pass(1_000);
    bench.assert_never("next film");
    bench.assert_never("LeaveWindow");
}

#[test]
fn an_episode_that_cannot_be_had_goes_back_to_the_page_behind() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.controls_take = true;
    bench.hear(FilmNews::Ended);
    bench.ask(Request::GiveUp);
    assert!(bench.did("LeaveWindow"));
    // The window then takes the player's page away.
    bench.send(Event::LeaveScreen);
    bench.assert_order(&["LeaveWindow", "film 1 close", "ask stop session-1"]);
}

/// The controls stop it (`player_face/up_next.rs`), and nothing takes what its start had begun.
#[test]
fn back_while_the_next_episode_is_read_stops_it_and_this_one_plays_on() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.controls_take = true;
    bench.ask(Request::BeginStart);
    let begun = begun_for_next(&bench);
    let stops = VecDeque::from([vec![Request::DropStart]]);
    bench.world.controls_ask.insert("Back", stops);
    bench.send(Event::Back);
    assert!(bench.world.called_off.contains(&begun));
    bench.pass(1_000);
    bench.assert_never("film 1 close");
    assert_eq!(bench.film().now.media, Media::Playing);
    // Chosen again, it starts with a head start of its own.
    bench.forget();
    bench.ask(Request::BeginStart);
    let again = begun_for_next(&bench);
    bench.ask(next());
    assert!(again != begun && bench.did(&format!("next film Some({again})")));
}

/// Nothing begins, and what the close already does is done once.
#[test]
fn back_while_this_episode_closes_for_the_next_one_closes_the_player() {
    for step in ["stop", "restore", "close"] {
        let mut bench = Bench::playing(Delivery::Original);
        bench.world.controls_take = true;
        bench.ask(Request::BeginStart);
        let begun = begun_for_next(&bench);
        bench.forget();
        bench.hold(step).ask(next());
        assert!(!bench.did("next film") && !bench.has_ended(), "{step}");
        bench.send(Event::Back);
        bench.send(Event::Back);
        // An answer for the next one that comes only now.
        bench.ask(next());
        bench.let_go(step);
        bench.pass(1_000);
        assert!(bench.has_ended(), "{step}");
        assert!(bench.world.called_off.contains(&begun), "{step}");
        bench.assert_order(&["carry RecordReturn(Some(", "LeaveWindow"]);
        bench.assert_never("next film");
        assert_eq!(how_often(&bench, "carry RecordReturn"), 1, "{step}");
        let mut ordinary = Bench::playing(Delivery::Original);
        ordinary.forget();
        ordinary.send(Event::Back);
        for words in ["film 1 close", "ask stop", "ask restore", "LeaveWindow"] {
            let usual = how_often(&ordinary, words);
            assert_eq!(how_often(&bench, words), usual, "{step}: {words}");
        }
    }
}

fn how_often(bench: &Bench, words: &str) -> usize {
    let trace = bench.world.trace.iter();
    trace.filter(|line| line.starts_with(words)).count()
}

#[test]
fn once_the_next_player_is_there_back_is_that_ones() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(next());
    assert!(bench.did("next film"));
    bench.forget();
    bench.send(Event::Back);
    bench.assert_never("LeaveWindow");
    bench.assert_never("carry RecordReturn");
}

/// The start screen doesn't come back after a retry or a renewed session.
#[test]
fn a_visit_begins_once_as_it_was() {
    let mut bench = Bench::default();
    bench.send(Event::Loaded);
    bench.pass(1_000);
    assert!(bench.did("controls FilmBegan"));
    bench.forget();
    bench.end_session(None);
    bench.pass(1_000);
    assert!(bench.did("player: opened"));
    bench.assert_never("controls FilmBegan");
}

/// What the controls ask for when the film ends is done before anything else.
#[test]
fn the_controls_wishes_at_the_end_come_first() {
    let mut bench = Bench::playing(Delivery::Original);
    let wishes = VecDeque::from([vec![Request::BeginStart, next()]]);
    bench.world.controls_ask.insert("FilmEnds", wishes);
    bench.world.controls_take = true;
    bench.hear(FilmNews::Ended);
    bench.assert_order(&[
        "controls FilmEnds",
        "BeginNextHeadStart(",
        "next film Some(",
    ]);
}

/// The head start of the next episode that the viewer's card asked for.
fn begun_for_next(bench: &Bench) -> u64 {
    let number = bench.world.trace.iter().find_map(|line| {
        let number = line.strip_prefix("BeginNextHeadStart(")?;
        number.strip_suffix(')')?.parse().ok()
    });
    number.expect("a head start")
}

/// Every head start is given to a player or called off.
#[test]
fn a_head_start_that_no_episode_takes_is_called_off() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.controls_take = true;
    bench.hear(FilmNews::Ended);
    bench.ask(Request::BeginStart);
    let begun = begun_for_next(&bench);
    // The episode can't be had: the viewer goes back to the page.
    bench.ask(Request::GiveUp);
    bench.send(Event::LeaveScreen);
    bench.pass(1_000);
    assert!(bench.has_ended());
    assert!(bench.world.called_off.contains(&begun), "{begun}");
}
