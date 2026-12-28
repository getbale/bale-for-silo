//! Play and pause.

use std::collections::VecDeque;

use super::bench::Bench;
use super::plans::Delivery;
use crate::player_face::facts::Media;
use crate::player_face::request::Request;
use crate::player_flow::debug::Command;
use crate::player_flow::films::{Button, FilmNews};
use crate::player_flow::order::Event;
use crate::player_flow::playback_control::Control;

const PLAY: Command = Command::Control(Control::Play);
const PAUSE: Command = Command::Control(Control::Pause);

#[test]
fn a_toggle_pauses_and_plays_and_the_server_hears_the_place() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.ask(Request::Toggle("remote"));
    bench.assert_order(&["film 1 pause", "ask post 10 paused"]);
    assert_eq!(bench.film().now.media, Media::Paused);
    bench.forget();
    bench.ask(Request::Toggle("remote"));
    bench.assert_order(&["film 1 play", "ask post 10"]);
    assert_eq!(bench.film().now.media, Media::Playing);
    bench.assert_never("player: transport");
}

#[test]
fn the_debug_server_hears_the_place_and_the_state() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.debug(PAUSE);
    assert!(bench.did("reply 200 OK"), "{:#?}", bench.world.trace);
    // What is so already needs no order.
    bench.forget();
    bench.debug(PAUSE);
    bench.assert_never("film 1 pause");
    assert!(bench.did("reply 200 OK"));
    bench.debug(PLAY);
    assert!(bench.did("film 1 play"));
}

#[test]
fn a_film_that_takes_its_time_is_waited_for() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.obeys = false;
    bench.debug(PAUSE);
    bench.assert_never("reply");
    bench.pass(500);
    bench.film().now.media = Media::Paused;
    bench.hear(FilmNews::Runs);
    bench.assert_order(&["ask post 10.5 paused", "reply 200 OK"]);
}

#[test]
fn a_film_that_never_obeys_is_given_up_after_ten_seconds() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.world.obeys = false;
    bench.debug(PAUSE);
    bench.pass(10_000);
    assert!(
        bench.did(
            "reply 408 Request Timeout player did not change playback state within 10 seconds"
        )
    );
    bench.ask(Request::Toggle("media-key"));
    bench.pass(10_000);
    assert!(bench.did(
        "player: transport media-key Toggle not applied: 408 Request Timeout player did not change playback state within 10 seconds"
    ));
}

#[test]
fn nothing_plays_or_pauses_behind_another_flow() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hold("plan").ask(Request::PickAudio(1));
    bench.ask(Request::Toggle("remote"));
    bench.debug(PAUSE);
    bench.assert_never("film 1 pause");
    bench.assert_order(&[
        "player: transport remote Toggle not applied: 409 Conflict player is changing its playback pipeline",
        "reply 409 Conflict player is changing its playback pipeline",
    ]);
}

#[test]
fn a_film_without_a_picture_cannot_be_paused() {
    let mut bench = Bench::default();
    bench.debug(PAUSE);
    assert!(bench.did("reply 409 Conflict no active player pipeline"));
    bench.world.obeys = false;
    bench.send(Event::Loaded);
    bench.debug(PAUSE);
    assert!(bench.did("reply 409 Conflict player is still loading or buffering from open"));
}

#[test]
fn a_film_that_goes_meanwhile_answers_too() {
    for end in [
        (|bench| bench.send(Event::Back)) as fn(&mut Bench),
        // The failure pauses the film, which isn't what was asked for.
        |bench| {
            bench.world.obeys = true;
            bench.hear(FilmNews::Broke);
        },
        |bench| {
            bench.film().now.media = Media::None;
            bench.hear(FilmNews::Runs);
        },
    ] {
        let mut bench = Bench::playing(Delivery::Original);
        bench.world.obeys = false;
        bench.debug(PAUSE);
        end(&mut bench);
        assert!(bench.did("reply 409 Conflict player stopped during playback control"));
        bench.world.obeys = true;
    }
}

#[test]
fn the_systems_buttons_do_what_the_controls_would() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hear(FilmNews::Button(Button::Pause));
    assert_eq!(bench.film().now.media, Media::Paused);
    bench.hear(FilmNews::Button(Button::Play));
    assert_eq!(bench.film().now.media, Media::Playing);

    let asks = VecDeque::from([vec![Request::SeekTo(20.0)]]);
    bench.world.controls_ask.insert("SystemSkip", asks);
    bench.hear(FilmNews::Button(Button::Forward));
    bench.assert_order(&["controls SystemSkip", "film 1 seek 20"]);
}

/// One press can come by two ways.
#[test]
fn a_button_whose_key_was_heard_already_is_none() {
    let mut bench = Bench::playing(Delivery::Original);
    bench.hear(FilmNews::Button(Button::Pause));
    let is_paused = bench.film().now.media == Media::Paused;
    assert!(is_paused);
    bench.forget();
    bench.world.controls_take = true;
    bench.hear(FilmNews::Button(Button::Play));
    bench.assert_order(&["controls SystemToggle"]);
    bench.assert_never("film 1 play");
}
