//! Carries out what the face leaves after a call: the page's part through its callback, the calls to the server, the
//! pictures and the waits.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use bale_app::page::Call as _;
use bale_app::player_face::calls::{Answer, Call};
use bale_app::player_face::request::{NextPlay, Picture, PillAnswer, Request, Step, Timer};
use bale_core::abi_pictures;
use bale_core::api::{ApiError, Stop};
use bale_core::catalog::address::Address;
use serde_json::json;
use ui::log;

use super::super::app_abi::calls;
use super::super::app_abi::timers::Waiting;
use super::{Host, tell, with};

/// What the page is asked, and what comes with it.
#[repr(i32)]
#[derive(Clone, Copy)]
enum Kind {
    /// The text.
    Log = 0,
    /// The value: a second of the film.
    SeekTo = 1,
    /// The value, likewise.
    EndAt = 2,
    /// The text: the way it came.
    Toggle = 3,
    /// The number: the track.
    PickAudio = 4,
    PickSubtitle = 5,
    /// The number: 0 the pill's main button, 1 the one that keeps the quality, 2 Back.
    AnswerPill = 6,
    Retry = 7,
    Leave = 8,
    /// The text: the episode as JSON (`PlayedSeries`), or none.
    RecordReturn = 9,
    BeginStart = 10,
    ReadFigures = 11,
    /// The text: how it starts, as JSON. `bale_player_next_title` has its title.
    PlayNext = 12,
    GiveUp = 13,
    /// The number: whether they make room. The value: in how many milliseconds.
    CoverSubtitles = 14,
    /// The number: whether.
    HideSubtitles = 15,
    ShowHost = 16,
    LetHostFocus = 17,
    FocusHost = 18,
    FocusPage = 19,
    /// The text.
    Announce = 20,
    Toast = 21,
    ShowVersionNotice = 22,
    HideVersionNotice = 23,
}

impl Host {
    fn ask(&self, kind: Kind, number: i64, value: f64, text: &str) {
        let (text, length) = (text.as_ptr(), text.len());
        (self.ask)(self.context, kind as i32, number, value, text, length);
    }
}

/// In their order. An answer that is at hand already comes after all of them, before anything is on screen.
pub fn carry_out(player: u64, steps: Vec<Step>) {
    let mut known = Vec::new();
    for step in steps {
        match step {
            Step::Ask(request) => ask(player, request),
            Step::Call(call) => match at_hand(player, &call) {
                Some(answer) => known.push((call, answer)),
                None => make(player, call),
            },
            Step::Picture(picture, address) => get_picture(player, picture, &address),
            Step::Wait(timer, after) => wait(player, timer, after),
        }
    }
    for (call, answer) in known {
        answered(player, call, Ok(answer));
    }
}

/// The page hears nothing more once it has closed the player.
fn ask(player: u64, request: Request) {
    let Some(host) = with(player, |open| open.host) else {
        return;
    };
    let plain = |kind: Kind| host.ask(kind, 0, 0.0, "");
    let said = |kind: Kind, text: &str| host.ask(kind, 0, 0.0, text);
    let numbered = |kind: Kind, number: i64| host.ask(kind, number, 0.0, "");
    match request {
        Request::Log(line) => said(Kind::Log, &line),
        Request::SeekTo(target) => host.ask(Kind::SeekTo, 0, target, ""),
        Request::EndAt(target) => host.ask(Kind::EndAt, 0, target, ""),
        Request::Toggle(way) => said(Kind::Toggle, way),
        Request::PickAudio(index) => numbered(Kind::PickAudio, index.into()),
        Request::PickSubtitle(index) => numbered(Kind::PickSubtitle, index.into()),
        Request::AnswerPill(answer) => {
            let answer = match answer {
                PillAnswer::Primary => 0,
                PillAnswer::Keep => 1,
                PillAnswer::Back => 2,
            };
            numbered(Kind::AnswerPill, answer);
        }
        Request::Retry => plain(Kind::Retry),
        Request::Leave => plain(Kind::Leave),
        Request::RecordReturn(played) => {
            let played = played.map(|played| json!(played).to_string());
            said(Kind::RecordReturn, played.as_deref().unwrap_or_default());
        }
        Request::BeginStart => plain(Kind::BeginStart),
        Request::ReadFigures => plain(Kind::ReadFigures),
        Request::PlayNext(next) => play_next(player, host, *next),
        Request::GiveUp => plain(Kind::GiveUp),
        Request::CoverSubtitles {
            is_covered,
            milliseconds,
        } => host.ask(
            Kind::CoverSubtitles,
            is_covered.into(),
            milliseconds.into(),
            "",
        ),
        Request::HideSubtitles(is_hidden) => numbered(Kind::HideSubtitles, is_hidden.into()),
        Request::ShowHost(is_shown) => numbered(Kind::ShowHost, is_shown.into()),
        Request::LetHostFocus(takes_focus) => numbered(Kind::LetHostFocus, takes_focus.into()),
        Request::FocusHost => plain(Kind::FocusHost),
        Request::FocusPage => plain(Kind::FocusPage),
        Request::Announce(name) => said(Kind::Announce, &name),
        Request::Toast(text) => said(Kind::Toast, text),
        Request::ShowVersionNotice(text) => said(Kind::ShowVersionNotice, &text),
        Request::HideVersionNotice => plain(Kind::HideVersionNotice),
    }
}

fn play_next(player: u64, host: Host, next: NextPlay) {
    with(player, |open| open.next_title = Some(next.title));
    let start = json!({ "launch": next.launch, "episode_number_end": next.episode_number_end });
    host.ask(Kind::PlayNext, 0, 0.0, &start.to_string());
}

// ---- The server

fn at_hand(player: u64, call: &Call) -> Option<Answer> {
    let asks = call.may_be_at_hand();
    let session = asks.then(|| with(player, |open| Arc::clone(&open.session)))??;
    session.at_hand(|api| call.at_hand(api, &session.memory))
}

fn make(player: u64, call: Call) {
    let asker = with(player, |open| {
        let stop = if call.outlives_the_visit() {
            Arc::<Stop>::default()
        } else {
            Arc::clone(&open.stop)
        };
        (Arc::clone(&open.session), open.ui.clone(), stop)
    });
    if let Some((session, ui, stop)) = asker {
        calls::ask(session, ui, stop, call, move |call, answer| {
            answered(player, call, answer);
        });
    }
}

fn answered(player: u64, call: Call, answer: Result<Answer, ApiError>) {
    if let (Err(error), Some(host)) = (&answer, with(player, |open| open.host)) {
        let line = format!("player: {} {}", call.name(), calls::kind_of(error));
        host.ask(Kind::Log, 0, 0.0, &line);
    }
    tell(player, |face, now| {
        face.tell(now, |face, now| face.answered(call, answer, now))
    });
}

fn get_picture(player: u64, picture: Picture, address: &Address) {
    let Some(ui) = with(player, |open| open.ui.clone()) else {
        return;
    };
    let give = move |path: Option<PathBuf>| {
        tell(player, |face, now| {
            face.tell(now, |face, now| face.picture(picture, path, now))
        });
    };
    abi_pictures::file(
        address,
        Box::new(move |path, is_at_hand| {
            if is_at_hand {
                give(path);
            } else {
                ui.post(move || give(path));
            }
        }),
    );
}

// ---- Time

/// One at a time: a new wait takes the place of the one before.
fn wait(player: u64, timer: Timer, after: Duration) {
    let over = move || {
        tell(player, |face, now| {
            face.tell(now, |face, now| face.waited(timer, now))
        });
    };
    let started = Waiting::new(over).and_then(|mut waiting| {
        waiting.start(0, after)?;
        with(player, |open| open.timer = Some(waiting));
        Ok(())
    });
    if let Err(error) = started {
        log::write(&format!("no timer: {error}"));
    }
}
