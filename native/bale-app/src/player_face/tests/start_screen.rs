//! The start screen, and the bar of a wait after it.

use std::time::Duration;

use bale_core::api::ApiError;
use serde_json::json;
use ui::overlay::Piece;

use super::visit::*;
use crate::player_face::calls::{Answer, Call};
use crate::player_face::facts::Facts;
use crate::player_face::{Opened, PlayerFace, pieces};
use crate::test_spec::{Tokens, number_between, spec_file};

/// The film is on its way.
fn starting(opened: Opened) -> Visit {
    let mut visit = Visit::of(opened, settings(&[]));
    visit.facts.flags = Facts::ACTIVE | Facts::ANIMATIONS | Facts::STARTING;
    visit.with(PlayerFace::wait_changed);
    visit
}

fn film_with(more: serde_json::Value) -> serde_json::Value {
    let mut film = film();
    let more = more.as_object().unwrap().clone();
    film.as_object_mut().unwrap().extend(more);
    film
}

fn pictures(visit: &Visit) -> Vec<String> {
    let pieces = visit.screen.overlay.iter().flatten();
    pieces
        .filter_map(|piece| match piece {
            Piece::Picture { path, .. } => Some(path.display().to_string()),
            _ => None,
        })
        .collect()
}

fn has(visit: &Visit, kind: fn(&Piece) -> bool) -> bool {
    visit.screen.overlay.iter().flatten().any(kind)
}

fn has_bar(visit: &Visit) -> bool {
    has(visit, |piece| matches!(piece, Piece::LoadingBar { .. }))
}

fn has_start_shade(visit: &Visit) -> bool {
    has(visit, |piece| matches!(piece, Piece::StartShade(_)))
}

#[test]
fn it_is_there_at_once_and_takes_its_art_as_it_comes() {
    let film = film_with(json!({ "backdrop_url": "/b.jpg", "logo_url": "/l.png" }));
    let mut visit = starting(opened(&film));
    assert_eq!(visit.screen.texts(), ["Starting"]);
    assert!(has_bar(&visit) && has_start_shade(&visit));
    let asked = visit.take();
    assert!(asked.contains(&"subtitles hidden true".to_owned()));
    // Nothing on it takes the focus.
    assert!(!asked.iter().any(|word| word.starts_with("focus")));
    assert_eq!(visit.picture(Some("/backdrop")), "https://s.example/b.jpg");
    assert_eq!(pictures(&visit), ["/backdrop"]);
    assert_eq!(visit.picture(Some("/logo")), "https://s.example/l.png");
    assert_eq!(pictures(&visit), ["/backdrop", "/logo"]);
    // The drawing shows the name only when it can't read the logo.
    assert_eq!(visit.screen.texts(), ["Night Drive", "Starting"]);
}

#[test]
fn the_name_stands_where_no_logo_comes() {
    let visit = starting(opened(&film()));
    assert_eq!(visit.screen.texts(), ["Night Drive", "Starting"]);

    let mut visit = starting(opened(&film_with(json!({ "logo_url": "/l.png" }))));
    visit.picture(None);
    assert_eq!(visit.screen.texts(), ["Night Drive", "Starting"]);
}

#[test]
fn an_episode_has_its_line_and_the_logo_of_its_series() {
    let mut visit = starting(opened(&episode()));
    assert_eq!(visit.screen.texts(), ["S01E04 · Its own name", "Starting"]);
    let logo = Some(address("https://s.example/show.png"));
    let call = visit.answer(Ok(Answer::Logo(logo)));
    assert_eq!(
        call,
        Call::SeriesLogo {
            start: 1,
            series: "show".to_owned(),
            library: Some("9".to_owned())
        }
    );
    assert_eq!(visit.picture(Some("/logo")), "https://s.example/show.png");
    assert_eq!(pictures(&visit), ["/logo"]);

    for answer in [Ok(Answer::Logo(None)), Err(ApiError::Unreadable)] {
        let mut visit = starting(opened(&episode()));
        visit.answer(answer);
        assert!(visit.screen.shows("The Show"));
    }
}

#[test]
fn it_says_where_the_film_goes_on() {
    let at = |seconds: serde_json::Value| {
        film_with(json!({ "user_data": { "position_seconds": seconds } }))
    };
    // A film that goes on starts seven seconds earlier, but not one that has barely begun.
    for (saved, asked, keeps, text) in [
        (json!(600), None, false, "Resuming at 9:53"),
        (json!(600), None, true, "Resuming at 10:00"),
        (json!(600), Some(0.0), false, "Starting"),
        (json!(20), None, false, "Resuming at 0:20"),
        (json!(30), None, false, "Resuming at 0:23"),
        (json!(0), None, false, "Starting"),
        (json!(null), None, false, "Starting"),
        (json!(600), Some(3700.0), true, "Resuming at 1:01:40"),
    ] {
        let mut opened = opened(&at(saved));
        opened.override_position = asked;
        opened.keeps_place = keeps;
        let visit = starting(opened);
        assert!(
            visit.screen.shows(text),
            "{text}: {:?}",
            visit.screen.texts()
        );
    }
}

#[test]
fn it_fades_out_when_the_first_picture_is_there() {
    let mut visit = starting(opened(&film_with(json!({ "backdrop_url": "/b.jpg" }))));
    visit.start(1, &plan());
    visit.take();
    visit.with(PlayerFace::film_began);
    let fades = |visit: &Visit| has(visit, |piece| matches!(piece, Piece::Fade(150.0)));
    assert!(fades(&visit));
    // One that fades out takes no more art.
    visit.picture(Some("/backdrop"));
    assert!(pictures(&visit).is_empty());
    assert_eq!(visit.time_up(), Duration::from_millis(150));
    assert!(visit.screen.overlay.iter().all(Vec::is_empty));
    assert!(visit.take().contains(&"subtitles hidden false".to_owned()));
}

#[test]
fn without_animations_it_goes_at_once() {
    let mut visit = starting(opened(&film()));
    visit.set(Facts::ANIMATIONS, false);
    visit.with(PlayerFace::film_began);
    assert!(visit.timers.is_empty());
    assert!(visit.screen.overlay.iter().all(Vec::is_empty));
}

#[test]
fn an_error_takes_it_away() {
    let mut visit = starting(opened(&film()));
    visit.set(Facts::STARTING, false);
    visit.set(Facts::FAILED | Facts::ERROR, true);
    visit.with(PlayerFace::wait_changed);
    assert!(!has_start_shade(&visit));
}

#[test]
fn a_new_attempt_before_the_first_picture_shows_it_anew() {
    let mut visit = starting(opened(&film_with(json!({ "backdrop_url": "/b.jpg" }))));
    visit.set(Facts::STARTING, false);
    visit.set(Facts::FAILED, true);
    visit.with(PlayerFace::wait_changed);
    visit.set(Facts::FAILED, false);
    visit.set(Facts::STARTING, true);
    visit.with(PlayerFace::wait_changed);
    assert!(has_start_shade(&visit));
    // The first one's picture is not for it.
    visit.picture(Some("/early"));
    assert!(pictures(&visit).is_empty());
    visit.picture(Some("/late"));
    assert_eq!(pictures(&visit), ["/late"]);
}

#[test]
fn a_wait_shows_only_when_it_lasts_and_then_for_a_moment_at_least() {
    let mut visit = Visit::plays(&film());
    let mut wait = |waits: bool, milliseconds: i64| {
        visit.set(Facts::WAITS, waits);
        visit.wait(milliseconds);
        let is_shown = has_bar(&visit);
        // The error page waits for as long.
        assert_eq!(visit.face.shows_wait(), is_shown);
        is_shown
    };
    // A short one shows nothing.
    assert!(!wait(true, 0));
    assert!(!wait(true, 499));
    assert!(!wait(false, 1));
    // Each has to last by itself.
    assert!(!wait(true, 50));
    assert!(!wait(true, 499));
    assert!(wait(true, 1));
    assert!(wait(false, 1));
    assert!(wait(false, 498));
    assert!(!wait(false, 1));
    // One that begins again keeps it.
    assert!(!wait(true, 100));
    assert!(wait(true, 500));
    assert!(wait(false, 100));
    assert!(wait(true, 100));
    assert!(wait(true, 500));
    assert!(!wait(false, 1));
}

#[test]
fn a_wait_runs_in_the_bars_place_while_the_controls_are_up() {
    let mut visit = Visit::plays(&film());
    visit.set(Facts::WAITS, true);
    visit.wait(0);
    visit.wait(500);
    let is_on_timeline = |visit: &Visit| {
        has(visit, |piece| {
            matches!(piece, Piece::LoadingBar { timeline: true, .. })
        })
    };
    assert!(!is_on_timeline(&visit));
    assert!(has(&visit, |piece| matches!(piece, Piece::BufferShade(_))));
    visit.tap(ENTER);
    assert!(is_on_timeline(&visit));
    visit.tap(PAD_MENU);
    assert!(is_on_timeline(&visit));
}

/// ui-layout-loading.py `use_player()`: a bar on the bottom safe line, and a shade that starts a way above it.
#[test]
fn a_waits_bar_and_shade_are_where_the_spec_has_them() {
    let tokens = Tokens::xbox();
    let unit = tokens.number("/unit");
    let look = pieces::WaitBar {
        is_on_timeline: false,
        animates: true,
    };
    let canvas = ["/platform/canvas/0", "/platform/canvas/1"].map(|path| tokens.number(path));
    let size = (canvas[0].into(), canvas[1].into());
    let [
        Piece::BufferShade(shade),
        Piece::LoadingBar { rect: bar, .. },
    ] = &pieces::wait_bar(look, size)[..]
    else {
        panic!("a shade and a bar");
    };
    let script = spec_file("ui-layout-loading.py");
    let thickness = number_between(&script, "bar_y = C.B - ", "*u") * unit;
    let bar_top = tokens.number("/derived/safe_bottom") - thickness;
    let left = tokens.number("/derived/content_left");
    let width = tokens.number("/derived/content_width");
    assert_eq!(*bar, [left, bar_top, width, thickness]);
    let top = bar_top - number_between(&script, "top:{bar_y - ", "*u}px") * unit;
    assert_eq!(*shade, [0.0, top, canvas[0], canvas[1] - top]);
}

#[test]
fn a_start_that_took_long_ends_without_a_wait() {
    let mut visit = Visit::of(opened(&film()), settings(&[]));
    visit.set(Facts::WAITS, true);
    visit.start(1, &plan());
    visit.wait(0);
    visit.wait(600);
    assert!(has_start_shade(&visit));
    visit.set(Facts::WAITS, false);
    visit.with(PlayerFace::film_began);
    visit.time_up();
    // The spinner's own time still runs.
    assert!(visit.face.shows_wait());
    assert!(!has_bar(&visit));
    visit.set(Facts::WAITS, true);
    visit.wait(100);
    assert!(has_bar(&visit));
}

#[test]
fn a_later_attempt_has_only_the_bar() {
    let mut visit = Visit::plays(&film());
    visit.start(2, &plan());
    visit.set(Facts::STARTING | Facts::WAITS, true);
    visit.wait(0);
    visit.wait(500);
    assert!(has_bar(&visit) && !has_start_shade(&visit));
}
