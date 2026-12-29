//! What is read of the player on screen, and what it is made to do: `seek`, `playback`, `buffering`, `captions`, `audio-track` and
//! `fault/playback`.

use super::Around;
use super::answer::Answer;
use super::request::{Query, Request, time, whole};
use super::suboverlay::{Drawn, Subtitles};
use crate::player_flow::debug::{Command, NO_PIPELINE};
use crate::player_flow::playback_control::Control;

const SEEK_USAGE: &str = "seconds must be finite and non-negative; pause must be true or false\n";
const PLAYBACK_USAGE: &str = "state must be play, pause or toggle\n";
const CAPTIONS_USAGE: &str =
    "usage: GET /captions | POST /captions?action=cc|cc1|cc2|cc3|cc4|off\n";
const FRAME_TRACE_USAGE: &str = "usage: GET /frame-trace or POST /frame-trace?action=reset\n";
const AUDIO_USAGE: &str = "usage: GET /audio-track[?ordinal=<n>]\n";
const STALL_USAGE: &str = "usage: POST /buffering?action=stall&ms=1..120000 (default 8000)\n";

pub const NO_PAGE: &str = "no active player page\n";
const NO_PLAYER: &str = "no active player\n";
const DEFAULT_STALL_MS: i64 = 8000;
const LONGEST_STALL_MS: i64 = 120_000;

/// What the player says of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    Captions,
    AudioTracks,
    StartBudget,
    SeekWatchdog,
    Buffering,
    /// What the subtitles' layer counts.
    Subtitles,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    NoPlayer,
    /// There is one that has nothing to say of it, or is at work.
    Nothing,
    This(String),
}

/// The player on screen.
pub trait Playing {
    fn read_player(&self, what: Reads) -> Result<Said, Answer>;
    /// Its answer comes when the command is done, which may take a while. None: there is no player.
    fn order_player(&self, command: Command) -> Result<Option<Answer>, Answer>;
    /// The statistics' rows, read anew: a label and a value each. None: there is no player.
    fn player_rows(&self) -> Result<Option<Vec<(String, String)>>, Answer>;
    /// Other rows than before are hidden: the pane on screen shows the others now.
    fn show_other_rows(&self) -> Result<(), Answer>;
    /// The pictures of the film that came late, which are counted anew with `resets`. None: there is no player.
    fn frame_trace(&self, resets: bool) -> Result<Option<String>, Answer>;
    /// Draws these over the film, or none. None: there is no player.
    fn draw_subtitles(&self, subtitles: Option<Subtitles>) -> Result<Option<Drawn>, Answer>;
}

impl Said {
    /// None: there is no player. One that says nothing is an empty text.
    pub fn or_empty(self) -> Option<String> {
        match self {
            Self::NoPlayer => None,
            Self::Nothing => Some(String::new()),
            Self::This(text) => Some(text),
        }
    }

    pub fn or(self, without: &str) -> String {
        match self {
            Self::This(text) => text,
            _ => without.to_owned(),
        }
    }
}

pub fn read(around: &impl Around, what: Reads) -> Result<Option<String>, Answer> {
    around.read_player(what).map(Said::or_empty)
}

/// `without`: what is said where there is no player.
fn order(around: &impl Around, command: Command, without: &str) -> Answer {
    let answer = around.order_player(command);
    answer.map_or_else(
        |refused| refused,
        |answer| answer.unwrap_or_else(|| Answer::conflict(without)),
    )
}

/// To a second of the title, whatever clock the film has.
pub fn seek(query: &Query, around: &impl Around) -> Answer {
    let seconds = query.get("seconds").and_then(time);
    let pauses = match query.get("pause") {
        None | Some("false") => Some(false),
        Some("true") => Some(true),
        Some(_) => None,
    };
    let (Some(seconds), Some(pauses)) = (seconds, pauses) else {
        return Answer::bad(SEEK_USAGE);
    };
    order(around, Command::Seek { seconds, pauses }, NO_PIPELINE)
}

pub fn playback(query: &Query, around: &impl Around) -> Answer {
    let control = match query.get("state") {
        Some("play") => Control::Play,
        Some("pause") => Control::Pause,
        Some("toggle") => Control::Toggle,
        _ => return Answer::bad(PLAYBACK_USAGE),
    };
    order(around, Command::Control(control), NO_PIPELINE)
}

/// The pictures of the film that came late. A POST begins the count anew.
pub fn frame_trace(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let resets = request.method != "GET";
    let is_asked = if resets {
        query.len() == 1 && query.get("action") == Some("reset")
    } else {
        query.is_empty()
    };
    if !is_asked {
        return Answer::bad(FRAME_TRACE_USAGE);
    }
    match around.frame_trace(resets) {
        Ok(Some(trace)) => Answer::ok(trace),
        Ok(None) => Answer::conflict(NO_PAGE),
        Err(refused) => refused,
    }
}

/// The closed captions in the film, by the way that a pick in the subtitle menu goes. Never with a caption's text.
pub fn captions(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    if request.method == "GET" {
        if !query.is_empty() {
            return Answer::bad(CAPTIONS_USAGE);
        }
        return match read(around, Reads::Captions) {
            Ok(Some(captions)) => Answer::ok(format!("Captions: {captions}\n")),
            Ok(None) => Answer::conflict(NO_PAGE),
            Err(refused) => refused,
        };
    }
    let action = query.get("action").filter(|_| query.len() == 1);
    let channel = match action {
        Some("cc" | "cc1") => Some(1),
        Some("cc2") => Some(2),
        Some("cc3") => Some(3),
        Some("cc4") => Some(4),
        Some("off") => None,
        _ => return Answer::bad(CAPTIONS_USAGE),
    };
    around.log(&format!("Debug captions: {}", action.unwrap_or_default()));
    order(around, Command::PickCaptions(channel), NO_PAGE)
}

/// The tracks of the file that plays, or a pick of one by the way that the menu's goes. Never with a track's title.
pub fn audio_track(query: &Query, around: &impl Around) -> Answer {
    if !query.has_only(&["ordinal"]) {
        return Answer::bad(AUDIO_USAGE);
    }
    let Some(ordinal) = query.get("ordinal") else {
        return match around.read_player(Reads::AudioTracks) {
            Ok(Said::This(tracks)) => Answer::ok(tracks),
            Ok(_) => Answer::conflict(NO_PLAYER),
            Err(refused) => refused,
        };
    };
    let Some(track) = whole(ordinal) else {
        return Answer::bad(AUDIO_USAGE);
    };
    around.log(&format!("Debug audio-track: ordinal={track}"));
    let answer = order(around, Command::PickAudio(track), NO_PLAYER);
    let body = String::from_utf8_lossy(&answer.body);
    around.log(&format!(
        "Debug audio-track: {} {}",
        answer.status,
        body.trim_end()
    ));
    answer
}

/// What goes by the network's speed, or a wait that it hears of although there is none.
pub fn buffering(request: &Request, around: &impl Around) -> Answer {
    if request.method == "GET" {
        return match read(around, Reads::Buffering) {
            Ok(Some(state)) => Answer::ok(state),
            Ok(None) => Answer::conflict(NO_PLAYER),
            Err(refused) => refused,
        };
    }
    let query = &request.query;
    let ms = query.get("ms").map_or(Some(DEFAULT_STALL_MS), whole);
    let ms = ms.filter(|ms| (1..=LONGEST_STALL_MS).contains(ms));
    match ms.filter(|_| query.get("action") == Some("stall")) {
        Some(ms) => order(around, Command::Stall(ms), NO_PLAYER),
        None => Answer::bad(STALL_USAGE),
    }
}

/// The film fails as if it couldn't be decoded.
pub fn fault(around: &impl Around) -> Answer {
    let answer = order(around, Command::Fail, NO_PIPELINE);
    if !answer.is_ok() {
        return answer;
    }
    Answer::ok("injected playback decoding failure; one replan, then error\n")
}
