//! The controls, their bar and its clocks.

use serde_json::json;

use super::visit::*;
use crate::player_face::facts::{Facts, Media};

#[test]
fn the_controls_say_what_plays_and_what_can_be_done() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    let content = visit.screen.content.as_ref().unwrap();
    assert_eq!(
        (content.eyebrow.as_str(), content.title.as_str()),
        ("MOVIE · 2026", "Night Drive")
    );
    let button = |b: &ui::player_content::Button| {
        let right = if b.right { "right" } else { "" };
        [&b.glyph, &b.name, &b.label, &b.value, right].join("|")
    };
    let buttons: Vec<String> = content.buttons.iter().map(button).collect();
    assert_eq!(
        buttons,
        [
            "skip-back|Skip back 10 seconds|||",
            "play-pause|Play|||",
            "skip-forward|Skip forward 30 seconds|||",
            "audio|Audio|Audio|English|right",
            "subtitles|Subtitles|Subtitles|Off|right",
            "options|Options|Options||right",
            "close|Close|Close||right",
        ]
    );
    // The bar is broken where a chapter begins, but not at its own ends.
    assert_eq!(content.chapters, [0.3, 0.6]);
}

#[test]
fn an_episode_is_named_by_its_series_and_number() {
    let mut visit = Visit::plays(&episode());
    visit.tap(ENTER);
    let content = visit.screen.content.as_ref().unwrap();
    assert_eq!(content.eyebrow, "THE SHOW · S01E04");
    assert_eq!(content.title, "Its own name");
    // One audio track is no choice.
    assert!(visit.button("audio").is_none());

    let mut double = opened(&episode());
    double.episode_number_end = Some(5);
    let mut visit = Visit::plays_with(double, &[]);
    visit.tap(ENTER);
    assert_eq!(
        visit.screen.content.as_ref().unwrap().eyebrow,
        "THE SHOW · S01E04–E05"
    );
}

#[test]
fn what_is_neither_a_film_nor_an_episode_has_a_name_alone() {
    let mut extra = film();
    extra["type"] = json!("video");
    extra["year"] = json!(null);
    let mut visit = Visit::plays(&extra);
    visit.tap(ENTER);
    let content = visit.screen.content.as_ref().unwrap();
    assert_eq!(
        (content.eyebrow.as_str(), content.title.as_str()),
        ("", "Night Drive")
    );
}

#[test]
fn they_hide_five_seconds_after_the_last_key() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.wait(4000);
    // Any key counts, also one that does nothing.
    visit.key(70, true, true);
    visit.take();
    visit.wait(4999);
    assert!(visit.screen.are_controls_shown);
    visit.wait(1);
    assert!(!visit.screen.are_controls_shown);
    assert_eq!(
        visit.take(),
        ["host takes focus false", "host shown false", "focus page"]
    );
    visit.wait(100);
    assert_eq!(visit.take(), ["subtitles covered false 160"]);
    // They go also while the film is paused.
    visit.facts.media = Media::Paused as u32;
    visit.tap(ENTER);
    visit.wait(5000);
    assert!(!visit.screen.are_controls_shown);
}

#[test]
fn the_bar_goes_with_the_film_four_times_a_second() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    let progress = |visit: &Visit| visit.screen.progress.clone().unwrap();
    let first = progress(&visit);
    assert_eq!((first.fraction, first.elapsed.as_str()), (0.1, "1:40"));
    assert_eq!(first.remaining, "−15:00 · Ends 8:15 PM");
    assert!(first.playing && !first.scrubbing);
    visit.facts.position = 101.0;
    visit.wait(200);
    assert_eq!(progress(&visit), first);
    visit.wait(100);
    assert_eq!(progress(&visit).elapsed, "1:41");
    assert_eq!(progress(&visit).remaining, "−14:59 · Ends 8:14 PM");
}

#[test]
fn the_clocks_know_long_films_other_speeds_and_unknown_lengths() {
    let mut visit = Visit::plays(&film());
    visit.facts.duration = 7200.0;
    visit.facts.position = 60.0;
    visit.facts.rate = 2.0;
    visit.tap(ENTER);
    let progress = visit.screen.progress.clone().unwrap();
    assert_eq!(progress.elapsed, "0:01:00");
    // 119 minutes at twice the speed.
    assert_eq!(progress.remaining, "−1:59:00 · Ends 8:59 PM");

    visit.facts.duration = f64::NAN;
    visit.wait(300);
    let progress = visit.screen.progress.clone().unwrap();
    assert_eq!(
        (progress.fraction, progress.elapsed.as_str()),
        (0.0, "1:00")
    );
    assert_eq!(progress.remaining, "—");

    // At the end there is no time at which it ends.
    visit.facts.duration = 60.0;
    visit.wait(300);
    assert_eq!(visit.screen.progress.clone().unwrap().remaining, "−0:00");
    // The bar is full, also past it.
    visit.facts.position = 90.0;
    visit.wait(300);
    let progress = visit.screen.progress.clone().unwrap();
    assert_eq!(
        (progress.fraction, progress.remaining.as_str()),
        (1.0, "−0:00")
    );
}

#[test]
fn the_end_can_be_tomorrow() {
    let mut visit = Visit::plays(&film());
    visit.facts.day_seconds = 86_000.0;
    visit.tap(ENTER);
    let progress = visit.screen.progress.clone().unwrap();
    assert_eq!(progress.remaining, "−15:00 · Ends 12:08 AM");
}

#[test]
fn a_scrub_moves_by_ten_seconds_and_seeks_once_it_is_chosen() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.tap(UP);
    assert_eq!((visit.screen.at(), visit.said()), ("bar", "Timeline"));
    visit.take();
    visit.tap(RIGHT);
    visit.tap(RIGHT);
    visit.tap(LEFT);
    visit.tap(RIGHT);
    let progress = visit.screen.progress.clone().unwrap();
    assert!(progress.scrubbing);
    assert_eq!(progress.elapsed, "2:00");
    // It isn't said when a film would end from there.
    assert_eq!(progress.remaining, "−14:40");
    // The controls wait for the viewer.
    visit.wait(20_000);
    assert!(visit.screen.are_controls_shown);
    assert!(visit.take_deeds().is_empty());
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["seek 120"]);
    let progress = visit.screen.progress.clone().unwrap();
    assert_eq!(
        (progress.scrubbing, progress.elapsed.as_str()),
        (false, "2:00")
    );
    // Without a scrub the bar plays and pauses.
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["toggle scrubber"]);
}

#[test]
fn a_scrub_begins_where_a_seek_goes_and_stays_in_the_film() {
    let mut visit = Visit::plays(&film());
    visit.facts.skip_target = 995.0;
    visit.tap(ENTER);
    visit.tap(UP);
    visit.tap(RIGHT);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["seek 1000"]);
    visit.facts.skip_target = 4.0;
    visit.tap(LEFT);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["seek 0"]);
}

#[test]
fn leaving_the_bar_ends_a_scrub() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.tap(UP);
    visit.tap(RIGHT);
    visit.tap(DOWN);
    assert_eq!(visit.screen.at(), "play-pause");
    assert!(!visit.screen.progress.as_ref().unwrap().scrubbing);
    visit.tap(UP);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["toggle scrubber"]);
}

#[test]
fn the_buttons_skip_pause_and_close() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    visit.tap(LEFT);
    visit.tap(ENTER);
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["seek 90", "seek 80"]);
    // The bar shows it at the next look.
    visit.wait(300);
    assert_eq!(visit.screen.progress.as_ref().unwrap().elapsed, "1:20");
    // With the controls up nothing else tells of a skip.
    assert!(!visit.screen.shows("−10s"));
    for _ in 0..6 {
        visit.tap(RIGHT);
    }
    assert_eq!(visit.screen.at(), "close");
    visit.tap(ENTER);
    assert_eq!(visit.take_deeds(), ["leave"]);
}

#[test]
fn the_bar_stands_as_soon_as_the_film_does() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    assert_eq!(visit.said(), "Pause");
    visit.facts.media = Media::Paused as u32;
    visit.wait(300);
    assert!(!visit.screen.progress.as_ref().unwrap().playing);
    assert_eq!(visit.said(), "Play");
    // A wait for the network is no pause.
    visit.facts.media = Media::Buffering as u32;
    visit.wait(300);
    assert!(visit.screen.progress.as_ref().unwrap().playing);
}

#[test]
fn the_subtitles_make_room_for_the_controls_and_not_for_the_shelf() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    let covers = |visit: &mut Visit| {
        let mut asked = visit.take();
        asked.retain(|word| word.starts_with("subtitles "));
        asked
    };
    assert_eq!(covers(&mut visit), ["subtitles covered true 160"]);
    visit.tap(PAD_MENU);
    assert_eq!(
        covers(&mut visit),
        ["subtitles hidden true", "subtitles covered false 160"]
    );
    visit.set(Facts::ANIMATIONS, false);
    visit.back();
    assert_eq!(
        covers(&mut visit),
        ["subtitles hidden false", "subtitles covered true 0"]
    );
}

#[test]
fn a_skip_says_how_far_for_a_moment() {
    let mut visit = Visit::plays(&film());
    visit.tap(RIGHT_TRIGGER);
    assert!(visit.screen.shows("+30s"));
    visit.wait(1100);
    // Every press begins the time again.
    visit.tap(RIGHT_TRIGGER);
    visit.wait(1199);
    assert!(visit.screen.shows("+30s"));
    assert!(visit.screen.shows("2:40"));
    visit.wait(1);
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn the_skips_of_the_system_say_it_too_and_a_failed_one_takes_it_back() {
    let mut visit = Visit::plays(&film());
    visit.with(|face, now| face.system_skip(false, now));
    assert_eq!(visit.take_deeds(), ["seek 90"]);
    assert!(visit.screen.shows("−10s"));
    visit.with(crate::player_face::PlayerFace::hide_skip_feedback);
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn nothing_is_said_of_a_skip_while_the_viewer_is_away() {
    let mut visit = Visit::plays(&film());
    visit.tap(RIGHT_TRIGGER);
    visit.set(Facts::SUSPENDED, true);
    visit.wait(100);
    assert!(visit.screen.texts().is_empty());
}

#[test]
fn a_track_that_changes_is_named_at_once() {
    let mut visit = Visit::plays(&film());
    visit.tap(ENTER);
    let mut plan = plan();
    plan["selected_tracks"] = json!({ "audio": { "index": 1 }, "subtitle": { "index": 1 } });
    visit.take_plan(&plan);
    visit.with(|face, now| face.tracks(Default::default(), now));
    assert_eq!(visit.button("audio").unwrap().value, "Japanese");
    assert_eq!(visit.button("subtitles").unwrap().value, "French");
    let figures = visit.face.subtitles_in_figures();
    assert_eq!(figures.as_deref(), Some("French"));
}

#[test]
fn the_figures_say_off_without_subtitles_and_nothing_before_a_plan() {
    let off = Visit::plays(&episode()).face.subtitles_in_figures();
    assert_eq!(off.as_deref(), Some("Off"));
    let mut visit = Visit::of(opened(&film()), settings(&[]));
    visit.with(|face, now| face.begin_attempt(1, now));
    assert_eq!(visit.face.subtitles_in_figures(), None);
}
