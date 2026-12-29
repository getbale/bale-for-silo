//! Leaving the page and coming back to it, with and without something played or changed.

use std::sync::Arc;

use bale_core::title_choice::Viewer;
use serde_json::Value;

use bale_core::api::ApiError;

use super::*;
use crate::host::{Playback, PlayedSeries};

const TITLE: &str = "catalog/items/show";

/// A visit with what the player left.
fn after_player(played: Option<PlayedSeries>, saved_tracks: Value) -> Attach {
    let known = attach();
    let playback = Playback {
        played,
        saved_tracks: serde_json::from_value(saved_tracks).unwrap(),
        ..known.playback.unwrap()
    };
    Attach {
        playback: Some(playback),
        ..attach()
    }
}

fn left_at(episode: &str, season: i64) -> PlayedSeries {
    PlayedSeries {
        series_id: "show".to_owned(),
        episode_id: episode.to_owned(),
        season: Some(season),
        finished: None,
    }
}

fn played(episode: &str, season: i64) -> Attach {
    after_player(Some(left_at(episode, season)), Value::Null)
}

#[test]
fn the_page_comes_back_as_it_was_left() {
    let mut visit = on_episodes();
    visit.go_to(Action::Right, "1  Part 2-1");
    visit.key(Action::Down);
    assert_eq!(visit.on(), "Other");
    visit.leave();
    visit.is_slow = true;
    visit.enter_as(attach());
    assert_eq!(visit.screen.drawings, 1);
    assert_eq!(visit.on(), "Other");
    assert_eq!(play_label(&visit), "Resume S02E01");
    assert_eq!(reads(&visit, TITLE), 1);
}

#[test]
fn focus_comes_back_to_the_button_it_was_on() {
    let mut visit = series();
    visit.go_to(Action::Down, "Season 1, 2 episodes");
    // Neither a tab nor the synopsis is a place to come back to: focus starts at Play.
    return_to(&mut visit);
    assert_eq!(visit.on(), "Resume S01E01");

    let mut visit = film();
    visit.go_to(Action::Right, "More");
    return_to(&mut visit);
    assert_eq!(visit.on(), "More");
}

#[test]
fn a_return_from_the_player_is_on_the_episode_it_left_and_reads_the_title_again() {
    let mut visit = on_episodes();
    visit.select();
    visit.leave();
    visit.library().watch("1-1");
    visit.is_slow = true;
    visit.enter_as(played("1-2", 1));
    // At once, with the answers from before.
    assert_eq!(play_label(&visit), "Resume S01E02");
    assert_eq!(visit.on(), "2  Part 1-2");
    answer_all(&mut visit);
    let first = &visit.screen.content.sections[0].cards[0];
    assert_eq!(first.face.mark, Some(ui::card::Mark::Watched));
    let known = reads(&visit, TITLE);
    assert_eq!(known, 2);
    // The next return is one without the player.
    return_to(&mut visit);
    answer_all(&mut visit);
    assert_eq!(reads(&visit, TITLE), known);
}

#[test]
fn a_return_after_play_stays_on_play_which_plays_the_next_episode() {
    let mut visit = series();
    visit.select();
    visit.leave();
    visit.enter_as(played("1-2", 1));
    assert_eq!(visit.on(), "Resume S01E02");
}

/// An episode's page takes what the player left of its series.
#[test]
fn what_the_player_left_of_another_series_does_not_count() {
    let mut visit = visit(Silo::default(), "1-1", "episode");
    visit.leave();
    visit.enter_as(played("2-2", 2));
    assert_eq!(play_label(&visit), "Resume S02E02");
    visit.leave();
    let other = PlayedSeries {
        series_id: "other".to_owned(),
        ..left_at("1-2", 1)
    };
    visit.enter_as(after_player(Some(other), Value::Null));
    assert_eq!(play_label(&visit), "Resume S02E02");
}

/// The server holds the choice made in the player: the page's older one must not play instead of it (silo-roku 3ae62aa).
#[test]
fn a_choice_the_player_saved_clears_the_pages_pick() {
    for (opened, saved_for, is_cleared) in [
        ("show", "show", true),
        ("1-1", "show", true),
        ("show", "film", false),
    ] {
        let mut visit = visit(Silo::default(), opened, "series");
        visit.go_to(Action::Right, "More");
        visit.select();
        visit.choose("Subtitles");
        visit.choose("Off");
        let is_off = |visit: &Visit| {
            let details = &visit.screen.content.hero.details;
            details.contains("Subtitles off")
        };
        assert!(is_off(&visit));
        return_to(&mut visit);
        assert!(is_off(&visit));
        visit.leave();
        let saved = json!({ "owner_id": saved_for, "audio": false, "subtitle": true });
        visit.enter_as(after_player(None, saved));
        assert_eq!(is_off(&visit), !is_cleared, "{opened} {saved_for}");
    }
}

// ---- Something has changed meanwhile

#[test]
fn a_return_reads_the_title_again_only_when_something_has_changed() {
    let mut visit = series();
    // What the page changed itself before it was left is no change.
    visit.go_to(Action::Right, "More");
    visit.select();
    visit.choose("Add to Favorites");
    return_to(&mut visit);
    assert_eq!(reads(&visit, TITLE), 1);
    // Another page's write, or the end of a play that started elsewhere.
    visit.leave();
    drop(visit.memory.titles.begin_flag());
    visit.enter_as(attach());
    assert_eq!(reads(&visit, TITLE), 2);
    return_to(&mut visit);
    assert_eq!(reads(&visit, TITLE), 2);
}

/// The end of the page's own write, after the viewer left, is news for the page.
#[test]
fn a_write_that_ends_while_the_viewer_is_away_is_a_change() {
    let mut visit = film();
    visit.is_slow = true;
    let label = visit.buttons()[3].to_owned();
    visit.go_to(Action::Right, &label);
    visit.select();
    visit.leave();
    visit.answer();
    visit.enter_as(attach());
    assert!(waits(&visit).contains(&"the writes before a read"));
}

#[test]
fn what_a_return_reads_waits_for_the_writes_on_their_way() {
    let mut visit = series();
    visit.leave();
    let write = visit.memory.titles.begin_flag();
    visit.is_slow = true;
    visit.enter_as(attach());
    let settle = "the writes before a read";
    assert!(waits(&visit).contains(&settle));
    assert!(!waits(&visit).contains(&"a title's state"));
    // A start waits for them as well: the old position doesn't count any more.
    visit.select();
    assert!(!waits(&visit).contains(&"a title to play"));
    visit.library().watch("1-1");
    drop(write);
    answer(&mut visit, settle);
    assert!(waits(&visit).contains(&"a title's state"));
    answer(&mut visit, "a title to play");
    let Some(Request::OpenPlayer(play)) = visit.asked.last() else {
        panic!("{:?}", visit.asked);
    };
    let title = page::Page::handed_title(&visit.page, &play.content_id).unwrap();
    assert_eq!((&*title.content_id, title.flags.played), ("1-1", true));
}

/// The wait of a visit that is over says nothing to the next one, whose own is still on.
#[test]
fn only_the_last_wait_lets_everything_go() {
    let mut visit = series();
    visit.is_slow = true;
    for _ in 0..2 {
        visit.leave();
        drop(visit.memory.titles.begin_flag());
        visit.enter_as(attach());
    }
    let settle = "the writes before a read";
    let count = |visit: &Visit, name| waits(visit).iter().filter(|call| **call == name).count();
    assert_eq!(count(&visit, settle), 2);
    answer(&mut visit, settle);
    let state = "a title's state";
    assert_eq!(count(&visit, state), 1);
    answer(&mut visit, settle);
    assert_eq!(count(&visit, state), 2);
}

#[test]
fn a_page_that_failed_is_read_again_on_a_return() {
    let mut visit = visit(Silo::refusing(TITLE), "show", "series");
    visit.library().refused.clear();
    return_to(&mut visit);
    assert_eq!(play_label(&visit), "Resume S01E01");
}

/// What Auto goes by is read on each visit, and what can't be read then stays.
#[test]
fn the_settings_of_the_tracks_are_read_on_each_visit() {
    let profile = |language: &str| {
        json!({ "items": [{ "id": "own", "name": "Own", "language": language,
            "subtitle_language": "en", "subtitle_mode": "always" }] })
    };
    let silo = Silo::with("profiles", profile("ja"));
    let mut visit = before(silo, start("film", "movie"));
    visit.headers = vec![("X-Profile-Id".to_owned(), "own".to_owned())];
    let unknown = || {
        let mut attach = attach();
        attach.playback.as_mut().unwrap().audio_language = None;
        attach
    };
    let audio = |visit: &Visit| {
        let details = &visit.screen.content.hero.details;
        details.split(" · ").next().unwrap().to_owned()
    };
    visit.enter_as(unknown());
    assert_eq!(audio(&visit), "Japanese Stereo");
    visit.leave();
    visit.is_slow = true;
    visit.enter_as(unknown());
    visit.fail(ApiError::Unreadable);
    assert_eq!(audio(&visit), "Japanese Stereo");
    visit.is_slow = false;
    visit.leave();
    let language = profile("en");
    let profiles = "profiles".to_owned();
    visit.library().answers.insert(profiles, language);
    visit.enter_as(unknown());
    assert_eq!(audio(&visit), "English 5.1");
}

/// The host's part of it, until the settings are here.
#[test]
fn what_the_console_plays_counts_without_the_settings() {
    let mut visit = before(Silo::default(), start("film", "movie"));
    visit.is_slow = true;
    visit.enter_as(attach());
    let call = Call::Auto {
        audio_language: None,
    };
    let answer = Err(ApiError::Unreadable);
    visit.step(Event::Answered { call, answer });
    let Viewer { auto, .. } = &visit.page.viewer;
    let auto = auto.as_ref().unwrap();
    assert_eq!(auto.audio, visit.page.audio);
    assert_eq!((&auto.audio_language, &auto.subtitles), (&None, &None));
}

/// What the player is given stays the page's until it takes it.
#[test]
fn a_started_title_is_the_one_the_page_has() {
    let mut visit = film();
    visit.select();
    let handed = page::Page::handed_title(&visit.page, "film").unwrap();
    let shown = visit.page.title.title_to_start("film").unwrap();
    assert!(Arc::ptr_eq(handed, shown));
}
