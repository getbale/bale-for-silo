//! Which key does what, and who takes it.

use super::visit::*;
use crate::player_face::Press;
use crate::player_face::facts::{Facts, Media};

#[test]
fn a_player_that_is_gone_or_goes_takes_no_key() {
    for (flag, is_on) in [(Facts::ACTIVE, false), (Facts::LEAVING, true)] {
        let mut visit = Visit::plays(&film());
        visit.set(flag, is_on);
        assert!(!visit.tap(ENTER));
        assert!(!visit.tap(MEDIA_PLAY_PAUSE));
        assert!(visit.take_deeds().is_empty());
    }
}

#[test]
fn on_the_error_page_a_press_tries_again_once() {
    for key in [ENTER, SPACE, PAD_A] {
        let mut visit = Visit::plays(&film());
        visit.set(Facts::ERROR, true);
        assert!(visit.key(key, true, true));
        // Its repeats and its release are swallowed.
        assert!(visit.key(key, true, false));
        assert!(visit.key(key, false, false));
        assert_eq!(visit.take_deeds(), ["retry"]);
        // The error page has the directions.
        assert!(!visit.key(LEFT, true, true));
    }
}

#[test]
fn the_press_that_brings_the_controls_is_taken_to_its_release() {
    for key in [ENTER, PAD_A] {
        let mut visit = Visit::plays(&film());
        assert!(visit.key(key, true, true));
        assert!(visit.screen.are_controls_shown);
        assert_eq!(visit.screen.at(), "play-pause");
        // They would press Pause otherwise.
        assert!(visit.key(key, true, false));
        assert!(visit.key(key, false, false));
        assert!(visit.take_deeds().is_empty());
        assert!(visit.key(key, true, true));
        assert_eq!(visit.take_deeds(), ["toggle button"]);
    }
}

#[test]
fn a_direction_brings_the_controls_and_goes_on_in_them() {
    for key in [
        LEFT, UP, RIGHT, DOWN, 203, 204, 205, 206, 211, 212, 213, 214,
    ] {
        let mut visit = Visit::plays(&film());
        assert!(visit.tap(key));
        assert!(visit.screen.are_controls_shown);
        assert_eq!(visit.screen.at(), "play-pause");
    }
    let mut visit = Visit::plays(&film());
    visit.tap(RIGHT);
    visit.tap(RIGHT);
    assert_eq!(visit.screen.at(), "skip-forward");
}

#[test]
fn before_the_first_picture_only_leaving_does_something() {
    let mut visit = Visit::of(opened(&film()), settings(&[]));
    visit.start(1, &plan());
    for key in [
        ENTER,
        SPACE,
        RIGHT,
        MEDIA_PLAY_PAUSE,
        PAD_MENU,
        LEFT_TRIGGER,
        RIGHT_TRIGGER,
        NEXT_CHAPTER,
        PREVIOUS_CHAPTER,
    ] {
        assert!(visit.tap(key), "{key}");
    }
    assert!(visit.take_deeds().is_empty());
    assert!(!visit.screen.are_controls_shown);
    // No key of the player.
    assert!(!visit.tap(70));
    assert!(visit.tap(178));
    assert_eq!(visit.take_deeds(), ["log transport key=178 stop", "leave"]);
}

#[test]
fn what_has_played_once_takes_keys_in_a_later_attempt_too() {
    let mut visit = Visit::plays(&film());
    visit.start(2, &plan());
    visit.take();
    assert!(visit.tap(ENTER));
    assert!(visit.screen.are_controls_shown);
}

#[test]
fn one_press_that_comes_as_a_key_and_from_the_system_acts_once() {
    let mut visit = Visit::plays(&film());
    assert!(visit.tap(MEDIA_PLAY_PAUSE));
    let log = "log transport key=179 play-pause";
    assert_eq!(visit.take_deeds(), [log, "toggle key"]);
    let now = visit.facts.now_ms;
    assert!(!visit.face.accepts_system_toggle(now + 200));
    assert!(visit.face.accepts_system_toggle(now + 600));
    // The key after the system's: it is only logged.
    visit.facts.now_ms = now + 900;
    visit.tap(MEDIA_PLAY_PAUSE);
    assert_eq!(visit.take_deeds(), [log]);
    visit.facts.now_ms = now + 1200;
    visit.tap(MEDIA_PLAY_PAUSE);
    visit.facts.now_ms = now + 1300;
    visit.tap(MEDIA_PLAY_PAUSE);
    assert_eq!(visit.take_deeds(), [log, "toggle key", log, "toggle key"]);
}

#[test]
fn space_plays_and_pauses_unless_the_controls_have_it_or_a_shortcut() {
    let mut visit = Visit::plays(&film());
    visit.tap(SPACE);
    assert_eq!(
        visit.take_deeds(),
        ["log transport key=32 play-pause", "toggle key"]
    );
    let press = Press {
        key: SPACE,
        is_down: true,
        is_first: true,
        has_modifier: true,
    };
    assert!(!visit.press(press));
    assert!(visit.take_deeds().is_empty());
    // With the controls up it is no key of the player's, nor of theirs.
    visit.tap(ENTER);
    assert!(!visit.tap(SPACE));
    // The media key still acts.
    assert!(visit.tap(MEDIA_PLAY_PAUSE));
}

#[test]
fn the_bumpers_go_to_the_chapters_and_say_which() {
    let mut visit = Visit::plays(&film());
    visit.tap(NEXT_CHAPTER);
    assert_eq!(visit.take_deeds(), ["seek 300"]);
    // One without a name of its own is named by its number.
    assert!(visit.screen.shows("Chapter 2"));
    // From where the seek goes, not from where the film still is.
    visit.tap(NEXT_CHAPTER);
    assert_eq!(visit.take_deeds(), ["seek 600"]);
    assert!(visit.screen.shows("The end"));
    // No chapter after the last one.
    visit.tap(NEXT_CHAPTER);
    assert!(visit.take_deeds().is_empty());
    visit.arrive();
    // Shortly after a chapter's start Back goes to the one before, later to its own.
    visit.tap(PREVIOUS_CHAPTER);
    assert_eq!(visit.take_deeds(), ["seek 300"]);
    visit.facts.skip_target = f64::NAN;
    visit.facts.position = 610.0;
    visit.tap(PREVIOUS_CHAPTER);
    assert_eq!(visit.take_deeds(), ["seek 600"]);
}

#[test]
fn before_the_first_chapter_back_goes_to_the_start() {
    let mut film = film();
    film["versions"][0]["chapters"] =
        serde_json::json!([{ "start_seconds": 120 }, { "title": "Nowhere" }]);
    let mut visit = Visit::plays(&film);
    visit.tap(PREVIOUS_CHAPTER);
    assert_eq!(visit.take_deeds(), ["seek 0"]);
    assert!(visit.screen.shows("Start"));
}

#[test]
fn a_file_without_chapters_has_nowhere_to_go() {
    let mut visit = Visit::plays(&episode());
    assert!(visit.tap(NEXT_CHAPTER));
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn a_trigger_that_is_tapped_skips_as_it_is_let_go() {
    let mut visit = Visit::plays(&film());
    assert!(visit.key(RIGHT_TRIGGER, true, true));
    visit.wait(100);
    assert!(visit.take_deeds().is_empty());
    assert!(visit.key(RIGHT_TRIGGER, false, false));
    assert_eq!(visit.take_deeds(), ["seek 130"]);
    assert!(visit.screen.shows("+30s"));
    // The next press adds to it.
    visit.tap(RIGHT_TRIGGER);
    visit.tap(LEFT_TRIGGER);
    assert_eq!(visit.take_deeds(), ["seek 160", "seek 150"]);
    assert!(visit.screen.shows("−10s"));
}

#[test]
fn a_trigger_that_is_held_scans_and_seeks_as_it_is_let_go() {
    let mut visit = Visit::plays(&film());
    visit.key(RIGHT_TRIGGER, true, true);
    visit.wait(200);
    assert!(visit.take_deeds().is_empty());
    visit.wait(100);
    assert_eq!(visit.take_deeds(), ["log hold scan forward"]);
    assert!(visit.screen.shows("Fast-forward"));
    visit.key(RIGHT_TRIGGER, true, false);
    visit.wait(1000);
    // A minute for each second, and the bar's clock shows it.
    assert!(visit.screen.shows("2:40"));
    assert!(visit.take_deeds().is_empty());
    visit.key(RIGHT_TRIGGER, false, false);
    assert_eq!(visit.take_deeds(), ["seek 160"]);
    assert!(visit.screen.shows("Fast-forward"));

    visit.arrive();
    visit.key(LEFT_TRIGGER, true, true);
    visit.wait(300);
    visit.wait(5000);
    assert!(visit.screen.shows("Rewind"));
    visit.key(LEFT_TRIGGER, false, false);
    assert_eq!(visit.take_deeds(), ["log hold scan back", "seek 0"]);
}

/// A change of nothing is never said.
#[test]
fn after_a_scan_the_chip_keeps_its_word_until_it_goes() {
    for (key, word) in [(RIGHT_TRIGGER, "Fast-forward"), (LEFT_TRIGGER, "Rewind")] {
        let mut visit = Visit::plays(&film());
        visit.key(key, true, true);
        visit.wait(300);
        visit.wait(500);
        visit.key(key, false, false);
        for _ in 0..11 {
            assert!(visit.screen.shows(word));
            assert!(!visit.screen.shows("+0s"));
            visit.wait(100);
        }
        visit.wait(100);
        assert!(visit.screen.texts().is_empty());
        // The next press says its own change.
        visit.arrive();
        visit.tap(RIGHT_TRIGGER);
        assert!(visit.screen.shows("+30s"));
    }
}

/// An intro that is skipped by itself says nothing, and leaves the word that is there.
#[test]
fn a_silent_skip_after_a_scan_leaves_its_word() {
    let always = [("intro_skip_mode", serde_json::json!("always"))];
    let mut visit = Visit::plays_with(opened(&episode()), &always);
    visit.at(26.0);
    visit.key(RIGHT_TRIGGER, true, true);
    visit.wait(300);
    visit.wait(100);
    visit.key(RIGHT_TRIGGER, false, false);
    visit.arrive();
    visit.take();
    visit.wait(100);
    assert_eq!(
        visit.take_deeds(),
        ["log skip SkipIntro auto target=90", "seek 90"]
    );
    assert!(visit.screen.shows("Fast-forward"));
}

#[test]
fn a_scan_ends_without_a_seek_when_the_viewer_leaves_the_app() {
    let mut visit = Visit::plays(&film());
    visit.key(RIGHT_TRIGGER, true, true);
    visit.wait(300);
    visit.take();
    visit.set(Facts::SUSPENDED, true);
    visit.wait(100);
    visit.set(Facts::SUSPENDED, false);
    visit.key(RIGHT_TRIGGER, false, false);
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn without_a_place_to_seek_from_nothing_is_asked() {
    let mut visit = Visit::plays(&film());
    visit.set(Facts::CAN_SEEK, false);
    visit.tap(RIGHT_TRIGGER);
    visit.tap(NEXT_CHAPTER);
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn a_key_that_comes_again_from_the_layer_presses_nothing_twice() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.key(ENTER, true, true);
    visit.key(ENTER, true, false);
    assert_eq!(visit.take_deeds(), ["toggle button"]);
    assert_eq!(visit.facts.media, Media::Paused);
}

/// The controls go by the key itself, the shelf and what lies over the film by what the key stands for. A remote's Select
/// is Select by both.
#[test]
fn a_remotes_select_presses_in_the_controls_and_over_the_film() {
    let changed = Press {
        key: ENTER,
        is_down: true,
        is_first: true,
        has_modifier: false,
    };
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    assert!(visit.press_in_layer(changed, REMOTE_SELECT));
    assert_eq!(visit.take_deeds(), ["toggle button"]);

    let mut visit = Visit::plays(&film());
    visit.quality_pill(Some(super::buffering_pill::prompt()));
    visit.take_deeds();
    assert!(visit.press_in_layer(changed, REMOTE_SELECT));
    assert_eq!(visit.take_deeds(), ["pill Primary"]);
}

#[test]
fn a_remotes_select_is_select_everywhere() {
    // Hidden controls come up, and nothing else.
    let mut visit = Visit::plays(&film());
    assert!(visit.key(REMOTE_SELECT, true, true));
    assert!(visit.screen.are_controls_shown);
    assert_eq!(visit.screen.at(), "play-pause");
    assert!(visit.key(REMOTE_SELECT, true, false));
    assert!(visit.key(REMOTE_SELECT, false, false));
    assert!(visit.take_deeds().is_empty());
    // It presses the button there.
    assert!(visit.tap(REMOTE_SELECT));
    assert_eq!(visit.take_deeds(), ["toggle button"]);
    // The shelf's too.
    visit.tap(PAD_MENU);
    assert!(visit.key(REMOTE_SELECT, true, true));

    // A skip button under hidden controls.
    let mut visit = Visit::plays(&episode());
    visit.at(35.0);
    visit.take();
    assert_eq!(visit.said(), "Skip Intro");
    assert!(visit.tap(REMOTE_SELECT));
    assert_eq!(
        visit.take_deeds(),
        ["log skip SkipIntro target=90", "seek 90"]
    );

    // The error's Retry.
    let mut visit = Visit::plays(&film());
    visit.set(Facts::ERROR, true);
    assert!(visit.tap(REMOTE_SELECT));
    assert_eq!(visit.take_deeds(), ["retry"]);

    // On the start screen only leaving does something.
    let mut visit = Visit::of(opened(&film()), settings(&[]));
    visit.start(1, &plan());
    assert!(visit.tap(REMOTE_SELECT));
    assert!(visit.take_deeds().is_empty() && !visit.screen.are_controls_shown);
}

#[test]
fn a_select_that_comes_by_both_of_its_names_acts_once() {
    for (first, second) in [(REMOTE_SELECT, PAD_A), (PAD_A, REMOTE_SELECT)] {
        for is_overlapping in [true, false] {
            let press = |visit: &mut Visit| {
                assert!(visit.key(first, true, true));
                if !is_overlapping {
                    visit.key(first, false, false);
                }
                visit.facts.now_ms += 20;
                assert!(visit.key(second, true, true));
                assert!(visit.key(second, true, false));
                if is_overlapping {
                    visit.key(first, false, false);
                }
                assert!(visit.key(second, false, false));
                visit.facts.now_ms += 1000;
            };
            let mut visit = Visit::plays(&film());
            press(&mut visit);
            assert!(visit.screen.are_controls_shown);
            assert!(visit.take_deeds().is_empty());
            press(&mut visit);
            assert_eq!(visit.take_deeds(), ["toggle button"]);
            press(&mut visit);
            assert_eq!(visit.take_deeds(), ["toggle button"]);
            visit.set(Facts::ERROR, true);
            press(&mut visit);
            assert_eq!(visit.take_deeds(), ["retry"]);
        }
    }
    // Two presses of the same key are two.
    let mut visit = Visit::plays(&film());
    visit.tap(REMOTE_SELECT);
    visit.tap(REMOTE_SELECT);
    visit.tap(REMOTE_SELECT);
    assert_eq!(visit.take_deeds(), ["toggle button", "toggle button"]);
}
