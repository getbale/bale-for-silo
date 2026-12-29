//! Home: its own rule for reading its rows, what it follows, and what it says when it has none. The rule itself is
//! home_reads.rs's.

use bale_core::artwork_settings::{ArtworkSettings, EpisodeImages};
use bale_core::catalog::landing::Av1Title;
use bale_core::http_request::Failure;

use super::*;
use crate::card_menu::CardAction;

const LOST: ApiError = ApiError::NoAnswer(Failure::Lost);

fn empty() -> State {
    State::Empty {
        heading: "Nothing to watch yet".into(),
        hint: "Add media to your libraries or start watching to see it here.".into(),
        button: Some("Refresh".into()),
    }
}

fn error(message: &str) -> State {
    State::Error {
        message: message.into(),
        button: "Retry".into(),
    }
}

fn new_row(id: &str) -> Option<Vec<Value>> {
    Some(vec![row("new", vec![film(id)])])
}

/// Home with its rows, and a server that takes its time from now on.
fn read_home() -> Visit {
    let mut visit = visit(home(), library());
    visit.is_slow = true;
    visit
}

fn asked_artwork(visit: &mut Visit) -> Vec<ArtworkSettings> {
    let asked = std::mem::take(&mut visit.asked).into_iter();
    let artwork = asked.filter_map(|request| match request {
        Request::KeepArtwork { artwork } => Some(artwork),
        _ => None,
    });
    artwork.collect()
}

#[test]
fn it_shows_its_skeleton_and_then_its_rows() {
    let mut visit = Visit::of(LandingPage::new(home()), library());
    visit.is_slow = true;
    visit.enter();
    let title = Request::Page {
        title: "Home".into(),
    };
    assert_eq!(visit.asked, [title]);
    assert_eq!(visit.screen.state, State::Loading);
    let described = "landing=home state=loading rows=0";
    assert!(visit.page.describe().starts_with(described));
    // One read: that of the first showing.
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!((visit.rows().len(), visit.on()), (3, Focus::Card(0, 0)));
    assert!(visit.waiting.is_empty());
}

#[test]
fn an_empty_home_says_so_and_refreshes() {
    let mut library = self::library();
    library.rows = Some(Vec::new());
    let mut visit = visit(home(), library);
    assert_eq!(visit.screen.state, empty());
    assert_eq!(visit.on(), Focus::Button);
    visit.library().rows = self::library().rows;
    visit.is_slow = true;
    visit.button();
    assert_eq!(visit.screen.state, State::Loading);
    visit.answer();
    assert_eq!(visit.rows().len(), 3);
}

#[test]
fn a_first_read_that_fails_says_why_and_retries() {
    for (failure, message) in [
        (LOST, "Network error. Check your connection."),
        (ApiError::Unreadable, "Failed to load home sections"),
        (
            crate::failure_text::refused(500, Some("Failure"), Some("Home is unavailable")),
            "Home is unavailable",
        ),
    ] {
        let mut visit = Visit::of(LandingPage::new(home()), library());
        visit.is_slow = true;
        visit.enter();
        visit.fail(failure);
        assert_eq!(visit.screen.state, error(message));
        assert!(visit.waiting.is_empty());
        visit.button();
        assert_eq!(visit.screen.state, State::Loading);
        visit.answer();
        assert_eq!(visit.screen.state, State::Content);
    }
}

/// Home whose first read had no answer.
fn failed_home() -> Visit {
    let mut visit = Visit::of(LandingPage::new(home()), library());
    visit.is_slow = true;
    visit.enter();
    visit.fail(LOST);
    visit.new_requests();
    visit
}

/// ST-2. After 1, 2 and 4 seconds: home_reads.rs.
#[test]
fn a_first_read_that_failed_is_made_again_three_times_behind_the_error() {
    let mut visit = failed_home();
    let shown = error("Network error. Check your connection.");
    for _ in 0..3 {
        assert!(visit.waiting.is_empty());
        visit.time_up();
        assert_eq!((visit.waiting.len(), &visit.screen.state), (1, &shown));
        // Another failure changes nothing, whatever it says.
        visit.fail(crate::failure_text::refused(503, None, Some("Busy")));
        assert_eq!((visit.on(), &visit.screen.state), (Focus::Button, &shown));
        assert_eq!(visit.new_requests(), []);
    }
    assert!(visit.waiting.is_empty() && visit.waits.is_empty());
}

#[test]
fn what_a_later_try_reads_takes_the_place_of_the_error() {
    let mut visit = failed_home();
    visit.time_up();
    visit.answer();
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!((visit.rows().len(), visit.on()), (3, Focus::Card(0, 0)));
    assert!(visit.waiting.is_empty() && visit.waits.is_empty());

    let mut visit = failed_home();
    visit.library().rows = Some(Vec::new());
    visit.time_up();
    visit.answer();
    assert_eq!(visit.screen.state, empty());
    assert!(visit.waits.is_empty());
}

#[test]
fn retry_starts_at_once_and_the_tries_begin_anew() {
    // While a try is waited for, and while one is on its way.
    for is_reading in [false, true] {
        let mut visit = failed_home();
        if is_reading {
            visit.time_up();
        }
        visit.button();
        assert_eq!(visit.screen.state, State::Loading);
        if is_reading {
            // It counts for nothing any more.
            visit.fail(LOST);
            assert_eq!(visit.screen.state, State::Loading);
        } else {
            visit.time_up();
        }
        assert_eq!(visit.waiting.len(), 1);
        for _ in 0..3 {
            visit.fail(LOST);
            visit.time_up();
            assert_eq!(visit.waiting.len(), 1);
        }
        visit.fail(LOST);
        assert!(visit.waiting.is_empty() && visit.waits.is_empty());
    }
}

#[test]
fn a_failure_that_cannot_pass_waits_for_the_viewer() {
    for failure in [
        ApiError::Unreadable,
        crate::failure_text::refused(403, None, None),
    ] {
        let mut visit = Visit::of(LandingPage::new(home()), library());
        visit.is_slow = true;
        visit.enter();
        visit.fail(failure);
        assert_eq!(visit.on(), Focus::Button);
        assert!(visit.waiting.is_empty() && visit.waits.is_empty());
    }
}

#[test]
fn a_server_that_is_back_has_home_read_at_once_with_all_its_tries() {
    // While a try is waited for, after the last one, and while one is on its way.
    for tries in 0..5 {
        let mut visit = failed_home();
        for _ in 0..tries.min(3) {
            visit.time_up();
            visit.fail(LOST);
        }
        let is_reading = tries == 4;
        if is_reading {
            visit.told(Told::ServerBack);
        }
        visit.told(Told::ServerBack);
        let message = "Network error. Check your connection.";
        assert_eq!(visit.screen.state, error(message));
        for _ in 0..3 {
            assert_eq!(visit.waiting.len(), 1, "{tries}");
            visit.fail(LOST);
            visit.time_up();
        }
        visit.answer();
        assert_eq!(visit.screen.state, State::Content);
        visit.told(Told::ServerBack);
        assert!(visit.waiting.is_empty() && visit.waits.is_empty());
    }
}

#[test]
fn rows_whose_reading_failed_come_when_the_server_is_back_and_what_was_refused_does_not() {
    let mut visit = read_home();
    visit.is_slow = true;
    visit.come_back();
    visit.fail(crate::failure_text::refused(403, None, None));
    visit.told(Told::ServerBack);
    assert!(visit.waiting.is_empty() && visit.waits.is_empty());
    visit.come_back();
    visit.fail(LOST);
    visit.told(Told::ServerBack);
    visit.library().rows = new_row("z");
    visit.answer();
    assert_eq!(visit.rows().len(), 1);
}

#[test]
fn no_try_is_made_while_home_is_away_and_the_return_reads_at_once() {
    let mut visit = failed_home();
    visit.time_up();
    visit.leave();
    assert!(visit.waiting.is_empty() && visit.waits.is_empty());
    visit.enter();
    let message = "Network error. Check your connection.";
    assert_eq!(visit.screen.state, error(message));
    assert_eq!(visit.waiting.len(), 1);
    for _ in 0..3 {
        visit.fail(LOST);
        visit.time_up();
    }
    visit.answer();
    assert_eq!(visit.screen.state, State::Content);
}

#[test]
fn a_return_shows_the_rows_at_once_and_reads_once_more() {
    let mut visit = read_home();
    visit.come_back();
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!((visit.waiting.len(), visit.screen.drawings), (1, 1));
    visit.library().rows = new_row("z");
    visit.answer();
    assert_eq!((visit.rows().len(), visit.rows()[0].1[0]), (1, "z"));
    assert!(visit.waiting.is_empty());
}

#[test]
fn a_first_read_ends_while_home_is_away() {
    let mut visit = Visit::of(LandingPage::new(home()), library());
    visit.is_slow = true;
    visit.enter();
    visit.leave();
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    // Nothing is drawn or asked for a page that isn't there.
    assert_eq!(visit.screen.drawings, 0);
    assert_eq!(visit.new_requests(), []);
    visit.enter();
    assert_eq!(visit.screen.state, State::Content);
    assert_eq!(visit.waiting.len(), 1);
}

#[test]
fn a_first_read_that_is_still_on_its_way_at_the_return_is_enough() {
    let mut visit = Visit::of(LandingPage::new(home()), library());
    visit.is_slow = true;
    visit.enter();
    visit.come_back();
    assert_eq!(visit.screen.state, State::Loading);
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert_eq!(visit.rows().len(), 3);
    assert!(visit.waiting.is_empty());
}

#[test]
fn a_first_read_that_failed_while_home_was_away_is_said_at_the_return() {
    let mut visit = Visit::of(LandingPage::new(home()), library());
    visit.is_slow = true;
    visit.enter();
    visit.leave();
    visit.fail(LOST);
    visit.enter();
    let message = "Network error. Check your connection.";
    assert_eq!(visit.screen.state, error(message));
    // The return reads as well, without the skeleton.
    visit.answer();
    assert_eq!(visit.screen.state, State::Content);
}

#[test]
fn it_follows_its_profile_and_reads_what_changed() {
    let mut visit = read_home();
    assert_eq!(visit.follows.as_deref(), Some("profile"));
    visit.library().rows = new_row("z");
    // A burst is one read, and one after it.
    for _ in 0..3 {
        visit.outdated();
    }
    assert_eq!(visit.waiting.len(), 1);
    assert_eq!(visit.screen.state, State::Content);
    visit.answer();
    assert_eq!(visit.rows()[0].1[0], "z");
    assert_eq!(visit.waiting.len(), 1);
    visit.answer();
    assert!(visit.waiting.is_empty());
    visit.leave();
    assert_eq!(visit.follows, None);
    visit.enter();
    assert!(visit.follows.is_some());
}

#[test]
fn only_a_home_with_a_profile_follows_anything() {
    for feed in [Feed::Home { profile: None }].into_iter().chain(feeds()) {
        assert_eq!(visit(feed, library()).follows, None);
    }
}

#[test]
fn a_quiet_read_that_fails_keeps_the_rows_and_is_made_again() {
    let mut visit = read_home();
    visit.outdated();
    for _ in 0..3 {
        visit.fail(LOST);
        assert_eq!(visit.screen.state, State::Content);
        assert_eq!(visit.new_requests(), []);
        assert!(visit.waiting.is_empty());
        // What changes meanwhile waits with it.
        visit.outdated();
        assert!(visit.waiting.is_empty());
        visit.time_up();
        assert_eq!(visit.waiting.len(), 1);
    }
    visit.fail(LOST);
    assert!(visit.waiting.is_empty() && visit.waits.is_empty());
}

#[test]
fn leaving_ends_a_quiet_read_and_the_return_makes_it_again() {
    let mut visit = read_home();
    visit.outdated();
    visit.leave();
    assert!(visit.waiting.is_empty());
    visit.enter();
    assert_eq!(visit.waiting.len(), 1);
}

#[test]
fn an_empty_home_reads_quietly_without_its_skeleton() {
    let mut library = self::library();
    library.rows = Some(Vec::new());
    let mut visit = visit(home(), library);
    visit.is_slow = true;
    visit.outdated();
    assert_eq!(visit.screen.state, empty());
    visit.fail(LOST);
    let message = "Network error. Check your connection.";
    assert_eq!(visit.screen.state, error(message));
    // Retry takes the place of Home's own.
    visit.button();
    assert_eq!(visit.screen.state, State::Loading);
    visit.time_up();
    assert_eq!(visit.waiting.len(), 1);
    visit.library().rows = self::library().rows;
    visit.answer();
    assert_eq!(visit.rows().len(), 3);
}

#[test]
fn the_same_answer_draws_nothing() {
    let mut visit = visit(home(), library());
    visit.outdated();
    assert_eq!((visit.reads(), visit.screen.drawings), (2, 1));
}

#[test]
fn its_progress_rows_play_and_let_go() {
    let mut visit = visit(home(), library());
    let labels = visit.offered().unwrap();
    assert_eq!(labels.first(), Some(&"Resume"));
    assert_eq!(labels.last(), Some(&"Remove from Continue Watching"));
    visit.change_card(CardAction::RemoveFromHome);
    assert_eq!(visit.rows()[0].1[0], "a");
    // The server's event brings the next read, not the dismissal.
    assert_eq!(visit.reads(), 1);
}

#[test]
fn the_last_card_that_is_dismissed_leaves_it_empty() {
    let mut library = self::library();
    library.rows = Some(vec![row("continue_watching", vec![started("e", "s")])]);
    let mut visit = visit(home(), library);
    visit.change_card(CardAction::RemoveFromHome);
    assert_eq!(visit.screen.state, empty());
}

/// The settings by which an unwatched episode's still is hidden.
fn hiding() -> Option<Value> {
    Some(json!({ "items": [
        { "key": "ui.title_art", "value": false },
        { "key": "catalog.hide_unwatched_episode_images", "value": true },
    ] }))
}

#[test]
fn it_says_what_it_read_of_the_art_settings() {
    let mut visit = Visit::of(
        LandingPage::new(home()),
        Library {
            settings: hiding(),
            ..library()
        },
    );
    visit.enter();
    let read = ArtworkSettings {
        title_art: Some(false),
        episode_images: EpisodeImages::HideUnwatched,
    };
    assert_eq!(asked_artwork(&mut visit), [read]);
}

#[test]
fn what_the_host_knows_of_the_settings_counts_until_they_are_read() {
    let mut visit = Visit::of(LandingPage::new(home()), library());
    visit.is_slow = true;
    let known = ArtworkSettings {
        title_art: Some(false),
        episode_images: EpisodeImages::HideUnwatched,
    };
    let mut attach = test_visit::attach();
    attach.artwork = Some(known);
    visit.enter_as(attach);
    let Call::Home { home, .. } = &visit.waiting[0] else {
        panic!("another call");
    };
    assert_eq!(home.known, known);
}

#[test]
fn settings_that_were_read_for_an_earlier_visit_are_not_passed_on() {
    let mut visit = Visit::of(
        LandingPage::new(home()),
        Library {
            settings: hiding(),
            ..library()
        },
    );
    visit.is_slow = true;
    visit.enter();
    visit.come_back();
    visit.answer();
    assert_eq!(asked_artwork(&mut visit), []);
    visit.outdated();
    visit.answer();
    assert_eq!(asked_artwork(&mut visit).len(), 1);
}

#[test]
fn it_has_the_host_prepare_for_films_once_it_rests() {
    let prepared = |visit: &mut Visit| {
        let asked = std::mem::take(&mut visit.asked).into_iter();
        let prepared = asked.filter_map(|request| match request {
            Request::PrepareAtRest { after_ms, av1 } => Some((after_ms, av1)),
            _ => None,
        });
        Vec::from_iter(prepared)
    };
    let mut visit = visit(home(), library());
    assert_eq!(prepared(&mut visit), [(2000, None)]);
    // The same rows were on screen already.
    visit.outdated();
    assert_eq!(prepared(&mut visit), []);

    let mut film = film("v");
    film["overlay_summary"] = json!({ "resolution": "4K", "hdr": "HDR10", "video_codec": "AV1" });
    visit.library().rows = Some(vec![row("new", vec![film])]);
    visit.outdated();
    let av1 = Av1Title {
        resolution: Some("4K".into()),
        hdr: Some("HDR10".into()),
    };
    assert_eq!(prepared(&mut visit), [(2000, Some(av1))]);
    for feed in feeds() {
        assert_eq!(prepared(&mut self::visit(feed, library())), []);
    }
}

#[test]
fn a_home_of_a_viewer_who_left_does_nothing() {
    let mut visit = Visit::of(LandingPage::new(home()), library());
    let mut attach = test_visit::attach();
    attach.current = false;
    visit.enter_as(attach);
    assert_eq!((visit.reads(), visit.follows.is_none()), (0, true));
}
