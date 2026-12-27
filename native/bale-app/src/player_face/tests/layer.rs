//! A layer that can't be drawn, and the order of Back.

use super::visit::*;
use crate::player_face::PlayerFace;
use crate::player_face::facts::Facts;

const FAILED: [&str; 2] = [
    "log drawing layer could not open",
    "toast This couldn't open",
];

#[test]
fn a_layer_that_fails_leaves_the_film_alone_and_the_next_key_tries_again() {
    let mut visit = Visit::plays(&film());
    visit.screen.close_for_good();
    // The press is taken, and only says that there are no controls.
    assert!(visit.key(ENTER, true, true));
    assert_eq!(visit.take_deeds(), FAILED);
    assert!(visit.key(ENTER, true, false));
    assert!(visit.key(ENTER, false, false));
    // Time alone neither tries again nor says it again.
    visit.play_on(3.0);
    assert!(visit.take_deeds().is_empty());
    assert!(visit.tap(RIGHT_TRIGGER));
    assert_eq!(visit.take_deeds(), FAILED);

    visit.screen.fails = false;
    visit.tap(ENTER);
    assert!(visit.screen.are_controls_shown);
    assert_eq!(visit.screen.at(), "play-pause");
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn a_trigger_after_a_failure_skips_once_the_layer_is_back() {
    let mut visit = Visit::plays(&film());
    visit.screen.close_for_good();
    visit.tap(ENTER);
    visit.screen.fails = false;
    visit.take();
    visit.tap(RIGHT_TRIGGER);
    assert_eq!(visit.take_deeds(), ["seek 130"]);
}

#[test]
fn a_press_after_a_failure_goes_to_the_card_or_the_pill_that_waits() {
    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(super::buffering_pill::prompt()));
    visit.screen.close_for_good();
    visit.wait(100);
    visit.take();
    visit.screen.fails = false;
    visit.tap(ENTER);
    assert_eq!(visit.said(), "Lower quality");
    assert!(!visit.screen.are_controls_shown);
}

#[test]
fn a_layer_that_breaks_while_it_draws_ends_like_one_that_doesnt_open() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.take();
    visit.screen.broke = true;
    visit.screen.fails = true;
    visit.wait(100);
    assert_eq!(visit.take_deeds(), FAILED);
    assert!(!visit.screen.is_open);
    // Back has nothing to close: it leaves.
    visit.back();
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn a_page_without_a_size_shows_nothing_and_says_nothing() {
    let mut visit = Visit::of(opened(&film()), settings(&[]));
    visit.screen.has_room = false;
    visit.start(1, &plan());
    visit.set(Facts::WAITS, true);
    visit.wait(100);
    visit.wait(1000);
    assert!(visit.take_deeds().is_empty());
    visit.screen.has_room = true;
    visit.wait(100);
    assert!(visit.screen.shows("Starting"));
}

#[test]
fn back_closes_one_thing_for_each_press() {
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    // The timed pill is up, and over it the controls with a scrub.
    visit.tap(DOWN);
    visit.tap(UP);
    visit.tap(RIGHT);
    assert!(visit.screen.progress.as_ref().unwrap().scrubbing);
    visit.quality_pill(Some(super::buffering_pill::prompt()));
    visit.take();
    visit.back();
    assert!(!visit.screen.progress.as_ref().unwrap().scrubbing);
    assert!(visit.take_deeds().is_empty());
    visit.back();
    assert_eq!(visit.take_deeds(), ["log SkipIntro dismissed"]);
    visit.back();
    assert_eq!(visit.take_deeds(), ["pill Back"]);
    visit.with(|face, now| face.quality_pill(None, now));
    visit.take();
    visit.back();
    assert!(!visit.screen.are_controls_shown);
    assert!(visit.take_deeds().is_empty());
    visit.back();
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn back_from_the_shelf_returns_to_the_button_it_came_from() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    for _ in 0..2 {
        visit.tap(RIGHT);
    }
    assert_eq!(visit.screen.at(), "audio");
    visit.tap(ENTER);
    assert!(visit.screen.shelf.is_some());
    visit.back();
    assert!(visit.screen.shelf.is_none());
    assert!(visit.screen.are_controls_shown);
    assert_eq!(visit.screen.at(), "audio");
    assert!(visit.take_deeds().contains(&"read figures".to_owned()));
}

#[test]
fn a_player_that_shuts_down_takes_everything_from_the_screen() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.take();
    visit.set(Facts::ACTIVE, false);
    visit.with(PlayerFace::shut_down);
    assert!(!visit.screen.is_open);
    assert_eq!(
        visit.take(),
        [
            "host takes focus false",
            "host shown false",
            "subtitles covered false 160"
        ]
    );
    // Its late events do nothing.
    visit.wait(100);
    visit.with(PlayerFace::back);
    assert!(!visit.screen.is_open);
}

#[test]
fn a_new_size_draws_what_is_over_the_film_again() {
    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(super::buffering_pill::prompt()));
    let sent = visit.screen.sent;
    visit.with(PlayerFace::resized);
    assert_eq!(visit.screen.sent, sent);
    visit.screen.size = (1280.0, 720.0);
    visit.with(PlayerFace::resized);
    assert_eq!(visit.screen.sent, sent + 1);
}

#[test]
fn a_tick_in_which_nothing_changed_draws_nothing() {
    let mut visit = Visit::plays(&film());
    visit.play_on(1.0);
    let sent = visit.screen.sent;
    visit.play_on(3.0);
    assert_eq!(visit.screen.sent, sent);
    assert!(visit.take().is_empty());
    // The bar's clocks are the only thing that moves with the controls up.
    visit.tap(ENTER);
    let sent = visit.screen.sent;
    visit.wait(100);
    visit.wait(300);
    assert_eq!(visit.screen.sent, sent);
}
