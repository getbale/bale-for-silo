//! Skip Intro, Skip Recap, Skip Credits. The rules of when are bale-core's skip_markers/tests.rs.

use bale_core::skip_markers::{MarkerKind, MarkerTimeline};
use serde_json::json;
use ui::overlay::Piece;

use super::visit::*;
use crate::player_face::calls::{Answer, Call};
use crate::player_face::facts::{Facts, Media};

fn lift(visit: &Visit) -> f32 {
    let mut pieces = visit.screen.overlay.iter().flatten();
    let lift = pieces.find_map(|piece| match piece {
        Piece::SkipLift { y, .. } => Some(*y),
        _ => None,
    });
    lift.expect("the pill is up")
}

#[test]
fn it_takes_the_focus_as_it_comes_and_a_press_goes_past_the_intro() {
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    assert_eq!(visit.screen.texts(), ["Skip Intro"]);
    assert_eq!(visit.said(), "Skip Intro");
    assert!(visit.key(ENTER, true, true));
    assert_eq!(
        visit.take_deeds(),
        ["log skip SkipIntro target=90", "seek 90"]
    );
    assert!(visit.screen.texts().is_empty());
    // The release belongs to that press.
    assert!(visit.key(ENTER, false, false));
    assert!(!visit.screen.are_controls_shown);
}

#[test]
fn an_intro_that_was_skipped_by_itself_can_be_watched_after_all() {
    let settings = [("intro_skip_mode", json!("always"))];
    let mut visit = Visit::plays_with(opened(&episode()), &settings);
    visit.at(40.0);
    assert_eq!(
        visit.take_deeds(),
        ["log skip SkipIntro auto target=90", "seek 90"]
    );
    visit.arrive();
    visit.wait(100);
    assert_eq!(visit.screen.texts(), ["Intro skipped", "Watch Intro"]);
    visit.tap(ENTER);
    assert_eq!(
        visit.take_deeds(),
        ["log skip WatchIntro target=30", "seek 30"]
    );
}

#[test]
fn with_the_setting_off_there_is_none() {
    let settings = [("intro_skip_mode", json!("never"))];
    let mut visit = Visit::plays_with(opened(&episode()), &settings);
    visit.at(40.0);
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn a_setting_that_changes_while_the_film_plays_counts_at_once() {
    let mut visit = Visit::plays(&episode());
    change_settings(&visit.settings, &[("intro_skip_mode", json!("never"))]);
    visit.at(40.0);
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn a_scrub_and_a_held_trigger_keep_the_focus() {
    let mut visit = Visit::plays(&episode());
    visit.tap(ENTER);
    visit.tap(UP);
    visit.tap(RIGHT);
    visit.at(40.0);
    assert!(visit.screen.shows("Skip Intro"));
    assert_eq!(visit.said(), "Timeline");

    let mut visit = Visit::plays(&episode());
    visit.key(RIGHT_TRIGGER, true, true);
    visit.wait(300);
    visit.at(40.0);
    assert_ne!(visit.said(), "Skip Intro");
    // Select brings the controls then.
    visit.key(ENTER, true, true);
    assert!(visit.screen.are_controls_shown);
}

#[test]
fn it_stands_over_the_controls_and_up_from_the_bar_reaches_it() {
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    assert_eq!(lift(&visit), 0.0);
    // Down from the pill goes to the controls, and with them up to the bar.
    visit.tap(DOWN);
    assert_eq!(visit.screen.at(), "play-pause");
    assert_eq!(lift(&visit), -144.0);
    visit.tap(UP);
    visit.tap(UP);
    assert_eq!(visit.said(), "Skip Intro");
    visit.tap(DOWN);
    assert_eq!((visit.screen.at(), visit.said()), ("bar", "Timeline"));
    // A pill with the focus keeps it when the controls go.
    visit.tap(UP);
    visit.take();
    visit.wait(5000);
    assert!(!visit.screen.are_controls_shown);
    assert_eq!(visit.said(), "Skip Intro");
    assert!(!visit.take().contains(&"focus page".to_owned()));
}

#[test]
fn one_whose_time_ran_out_is_a_plain_button_beside_the_controls() {
    let mut visit = Visit::plays(&episode());
    visit.at(31.0);
    visit.play_on(11.0);
    assert!(visit.screen.texts().is_empty());
    visit.tap(ENTER);
    visit.wait(100);
    assert!(visit.screen.shows("Skip Intro"));
    // It doesn't take the focus, and Back is not for it.
    assert_eq!(visit.said(), "Pause");
    visit.tap(UP);
    visit.tap(UP);
    assert_eq!(visit.said(), "Skip Intro");
    visit.take();
    visit.back();
    assert!(!visit.screen.are_controls_shown);
}

#[test]
fn what_covers_it_makes_it_a_new_one() {
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    visit.tap(PAD_MENU);
    visit.wait(100);
    assert!(!visit.screen.shows("Skip Intro"));
    assert_eq!(visit.said(), "Info");
    visit.back();
    visit.wait(100);
    assert!(visit.screen.shows("Skip Intro"));
    assert_eq!(visit.said(), "Skip Intro");
}

#[test]
fn where_the_focus_goes_when_it_goes() {
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    visit.take();
    visit.at(95.0);
    assert!(visit.take().contains(&"focus page".to_owned()));
    // With the controls up, to the bar.
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    visit.tap(DOWN);
    visit.tap(UP);
    visit.tap(UP);
    visit.at(95.0);
    assert_eq!((visit.screen.at(), visit.said()), ("bar", "Timeline"));
    // With the buffering pill up, to that.
    let mut visit = Visit::plays(&episode());
    visit.quality_pill(Some(super::buffering_pill::prompt()));
    visit.at(40.0);
    assert_eq!(visit.said(), "Skip Intro");
    visit.at(95.0);
    assert_eq!(visit.said(), "Lower quality");
}

#[test]
fn a_skip_to_the_films_end_ends_it_there() {
    let mut film = film();
    film["versions"][0]["credits"] = json!({ "start": 900, "end": 999.5 });
    let mut visit = Visit::plays(&film);
    visit.at(910.0);
    assert!(visit.screen.shows("Skip Credits"));
    visit.tap(ENTER);
    assert_eq!(
        visit.take_deeds(),
        [
            "log skip SkipCredits target=999.5",
            "log skip reached the end of the file; ending playback",
            "end at 999.5",
            "leave"
        ]
    );
}

#[test]
fn the_time_stops_with_the_film() {
    let run = |visit: &Visit| {
        let mut pieces = visit.screen.overlay.iter().flatten();
        pieces.find_map(|piece| match piece {
            Piece::Fill(fill) => Some((fill.from, fill.ms)),
            _ => None,
        })
    };
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    visit.play_on(4.9);
    let (from, time) = run(&visit).unwrap();
    assert!(from == 0.0 && time == 10_000.0, "{from} {time}");
    visit.facts.media = Media::Paused as u32;
    visit.wait(100);
    visit.wait(100);
    let (from, time) = run(&visit).unwrap();
    assert!((0.48..0.52).contains(&from) && time == 0.0, "{from} {time}");
    // Paused, it stays as long as the viewer likes.
    visit.wait(60_000);
    assert!(visit.screen.shows("Skip Intro"));
}

#[test]
fn the_files_own_marks_come_after_the_titles() {
    let mut visit = Visit::plays(&episode());
    visit.wait(100);
    let mut calls = visit.calls.iter();
    let asked =
        calls.position(|call| matches!(call, Call::Markers { attempt: 1, file } if file == "42"));
    let call = visit.calls.remove(asked.expect("the marks are asked for"));
    let first = visit.face.describe_skip_markers();
    assert_eq!(
        first,
        "source=detail intro=1 recap=1 credits=1 mode=ask auto_credits=off pill=none focused=no"
    );
    let marks = MarkerTimeline::resolve(
        Some(&[
            (MarkerKind::Intro, 100.0, 160.0),
            (MarkerKind::Credits, 900.0, 950.0),
            (MarkerKind::Credits, 960.0, 1000.0),
        ]),
        None,
        None,
        None,
        None,
    );
    let answer = Ok(Answer::Markers(Some(marks)));
    visit.with(|face, now| face.answered(call, answer, now));
    assert_eq!(
        visit.take_deeds(),
        ["log markers intro=1 recap=0 credits=2"]
    );
    visit.at(110.0);
    assert_eq!(
        visit.face.describe_skip_markers(),
        "source=file intro=1 recap=0 credits=2 mode=ask auto_credits=off pill=SkipIntro focused=yes"
    );
}

#[test]
fn marks_that_were_asked_for_another_attempt_or_file_are_dropped() {
    let mut visit = Visit::plays(&episode());
    visit.wait(100);
    let ask = |visit: &mut Visit| {
        let mut calls = visit.calls.iter();
        let place = calls.position(|call| matches!(call, Call::Markers { .. }));
        visit.calls.remove(place.expect("the marks are asked for"))
    };
    let first = ask(&mut visit);
    let mut other = plan();
    other["source"]["media_file_id"] = json!("43");
    visit.take_plan(&other);
    visit.wait(100);
    let second = ask(&mut visit);
    assert_eq!(
        second,
        Call::Markers {
            attempt: 1,
            file: "43".to_owned()
        }
    );
    visit.take();
    let empty = || Ok(Answer::Markers(Some(MarkerTimeline::empty())));
    visit.with(|face, now| face.answered(first, empty(), now));
    assert!(visit.take_deeds().is_empty());
    visit.start(2, &other);
    visit.take();
    visit.with(|face, now| face.answered(second, empty(), now));
    assert!(visit.take_deeds().is_empty());
}

#[test]
fn a_new_attempt_offers_everything_again() {
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    visit.back();
    visit.wait(100);
    assert!(visit.screen.texts().is_empty());
    visit.start(2, &plan());
    visit.wait(100);
    assert!(visit.screen.shows("Skip Intro"));
}

#[test]
fn a_film_of_the_debug_server_has_none() {
    let mut film = opened(&episode());
    film.is_debug_url = true;
    let mut visit = Visit::plays_with(film, &[]);
    visit.at(40.0);
    assert!(visit.screen.texts().is_empty());
    assert!(visit.calls.is_empty());
}

#[test]
fn it_goes_while_the_viewer_is_away() {
    let mut visit = Visit::plays(&episode());
    visit.at(40.0);
    visit.set(Facts::SUSPENDED, true);
    visit.wait(100);
    assert!(visit.screen.texts().is_empty());
}
