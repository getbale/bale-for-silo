//! The page against a server. What it shows and why is tested in bale-core's `title_page/tests`.

mod cards;
mod menus;
mod opening;
mod plays;
mod returns;
mod seasons;
mod silo;
mod told;
mod writes;

use bale_core::title_choice::Launch;
use serde_json::json;
use ui::input::Action;

use self::silo::{Silo, Visit, attach, before, return_to, start};
use super::focus::{DWELL_TIMER, NAME_TIMER};
use super::*;
use crate::host::Play;

/// What the page asked the host for since the last time.
fn asked(visit: &mut Visit) -> Vec<Request> {
    std::mem::take(&mut visit.asked)
}

/// The page of the series, with everything it asked for.
fn series() -> Visit {
    visit(Silo::default(), "show", "series")
}

/// The same with focus on the first episode.
fn on_episodes() -> Visit {
    let mut visit = series();
    visit.go_to(Action::Down, "1  Part 1-1");
    visit
}

/// The page of the movie.
fn film() -> Visit {
    visit(Silo::default(), "film", "movie")
}

fn visit(silo: Silo, id: &str, kind: &str) -> Visit {
    let mut visit = before(silo, start(id, kind));
    visit.enter_as(attach());
    asked(&mut visit);
    visit
}

/// What Play is on: "Play S01E01".
fn play_label(visit: &Visit) -> String {
    let actions = &visit.screen.content.actions;
    actions
        .first()
        .map_or_else(String::new, |play| play.label.clone())
}

/// How often the server was asked for something at this path.
fn reads(visit: &Visit, path: &str) -> usize {
    let requests = visit.server.requests().into_iter();
    requests
        .filter(|request| request.path() == format!("/api/v2/{path}"))
        .count()
}

/// What the player starts with when nobody picked anything: subtitles that Auto shows are named.
fn auto() -> Launch {
    Launch {
        file_id: None,
        edition_id: None,
        audio_index: None,
        subtitle_index: Some(1),
        starts_over: false,
    }
}

fn play(content_id: &str) -> Play {
    Play {
        content_id: content_id.to_owned(),
        library: None,
        tracks: auto(),
        start: None,
        is_exact: false,
        episode_number_end: None,
    }
}

/// The server answers the first call with this name.
fn answer(visit: &mut Visit, name: &str) {
    let mut waiting = visit.waiting.iter();
    let index = waiting.position(|call| page::Call::name(call) == name);
    visit.answer_at(index.unwrap_or_else(|| panic!("{name} is not asked: {:?}", waits(visit))));
}

/// The names of the calls the server hasn't answered.
fn waits(visit: &Visit) -> Vec<&'static str> {
    visit.waiting.iter().map(page::Call::name).collect()
}

fn answer_all(visit: &mut Visit) {
    while !visit.waiting.is_empty() {
        visit.answer();
    }
}
