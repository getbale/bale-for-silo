//! What the debug server makes the next films do differently: `delivery`, `packet-source`, `start-budget` and `seek-watchdog`. In
//! memory only. An attempt reads them once, as it begins; the two limits count from the next mount and the next seek on.

use std::sync::{Mutex, MutexGuard, PoisonError};

use bale_core::player_session::delivery_choice::DeliveryChoice;

use super::Around;
use super::answer::Answer;
use super::playing::Reads;
use super::request::{Query, Request, whole};
use crate::player_flow::debug::{Hang, Switches};
use crate::player_host::debug::{Packets, Settings};

const BUDGET_KEYS: &[&str] = &["seconds", "hang"];
const START_USAGE: &str = "usage: GET /start-budget or POST /start-budget?seconds={1..120|default}&hang={none|open|ready}\n";
const START_SET_USAGE: &str =
    "usage: POST /start-budget?seconds={1..120|default}&hang={none|open|ready}\n";
const SEEK_USAGE: &str =
    "usage: GET /seek-watchdog or POST /seek-watchdog?seconds={1..120|default}&hang={none|once}\n";
const SEEK_SET_USAGE: &str =
    "usage: POST /seek-watchdog?seconds={1..120|default}&hang={none|once}\n";
const NEXT: &str = "applies to the next playback attempt";

#[derive(Debug, Default)]
pub struct PlayerSwitches {
    set: Mutex<Set>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Set {
    delivery: DeliveryChoice,
    packets: PacketsOf,
    /// None: as in a viewer's build.
    start_budget_ms: Option<i64>,
    /// For the next mount alone, so that the one after a failure opens.
    hang: Option<Hang>,
    seek_watchdog_ms: Option<i64>,
    /// The next local seek is watched, but never gets to the film.
    seek_hangs: bool,
}

/// `packet-source`: which films come as packets from somebody else than FFmpeg's demuxer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PacketsOf {
    /// As in a viewer's build: HuitzilAV reads MKV and MP4.
    #[default]
    Files,
    /// Another library reads the playlists as well.
    FilesAndHls,
    None,
}

impl PacketsOf {
    const WORDS: [(Self, &str); 3] = [
        (Self::Files, "files"),
        (Self::FilesAndHls, "on"),
        (Self::None, "off"),
    ];

    fn word(self) -> &'static str {
        let found = Self::WORDS.iter().find(|(which, _)| *which == self);
        found.map_or("off", |(_, word)| word)
    }

    fn of(word: &str) -> Option<Self> {
        let found = Self::WORDS.iter().find(|(_, known)| *known == word);
        found.map(|(which, _)| *which)
    }
}

impl PlayerSwitches {
    pub const fn new() -> Self {
        Self {
            set: Mutex::new(Set {
                delivery: DeliveryChoice::Auto,
                packets: PacketsOf::Files,
                start_budget_ms: None,
                hang: None,
                seek_watchdog_ms: None,
                seek_hangs: false,
            }),
        }
    }

    fn set(&self) -> MutexGuard<'_, Set> {
        self.set.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// For an attempt that begins. `packets`: the library, which is loaded only if it is wanted.
    pub fn put_into(&self, settings: &mut Settings, packets: impl FnOnce() -> Packets) {
        let set = *self.set();
        settings.delivery = set.delivery;
        settings.start_budget_ms = set.start_budget_ms;
        settings.seek_watchdog_ms = set.seek_watchdog_ms;
        settings.packets = (set.packets == PacketsOf::FilesAndHls).then(packets);
        settings.ffmpeg_reads_files = set.packets == PacketsOf::None;
    }

    pub fn take_hang(&self) -> Option<Hang> {
        self.set().hang.take()
    }

    pub fn take_seek_hang(&self) -> bool {
        std::mem::take(&mut self.set().seek_hangs)
    }
}

impl Set {
    fn describe_start(&self) -> String {
        let hang = match self.hang {
            None => "none",
            Some(Hang::Open) => "open",
            Some(Hang::Ready) => "ready",
        };
        let release = Switches::default().start_budget_ms;
        describe("start-budget", self.start_budget_ms, release, hang)
    }

    fn describe_seek(&self) -> String {
        let hang = if self.seek_hangs { "once" } else { "none" };
        let release = Switches::default().seek_watchdog_ms;
        describe("seek-watchdog", self.seek_watchdog_ms, release, hang)
    }
}

fn describe(name: &str, ms: Option<i64>, release: i64, hang: &str) -> String {
    let ms = ms.unwrap_or(release);
    let default = if ms == release { " (default)" } else { "" };
    format!("{name}={}s{default} hang={hang}\n", ms / 1000)
}

/// `seconds` as milliseconds. The outer None: that is no limit; the inner one: as in a viewer's build.
fn limit(seconds: &str) -> Option<Option<i64>> {
    if seconds == "default" {
        return Some(None);
    }
    let seconds: i64 = whole(seconds).filter(|seconds| (1..=120).contains(seconds))?;
    Some(Some(seconds * 1000))
}

/// What of `seconds` and `hang` is there. None: one of them can't be read, so that neither is set.
fn limit_and_hang<T>(
    query: &Query,
    hang: impl FnOnce(&str) -> Option<T>,
) -> Option<(Option<Option<i64>>, Option<T>)> {
    if query.is_empty() || !query.has_only(BUDGET_KEYS) {
        return None;
    }
    let seconds = match query.get("seconds") {
        Some(seconds) => Some(limit(seconds)?),
        None => None,
    };
    let hang = match query.get("hang") {
        Some(word) => Some(hang(word)?),
        None => None,
    };
    Some((seconds, hang))
}

// ---- The commands

pub fn delivery(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let switches = around.switches();
    if request.method == "GET" {
        if !query.is_empty() {
            return Answer::bad("delivery status takes no query keys\n");
        }
        let mode = delivery_word(switches.set().delivery);
        return Answer::ok(format!("Delivery mode: {mode}; {NEXT}\n"));
    }
    let mode = query.get("mode").filter(|_| query.len() == 1);
    let choice = match mode {
        Some("auto") => DeliveryChoice::Auto,
        Some("hls") => DeliveryChoice::Hls,
        Some("hls-h264") => DeliveryChoice::HlsH264,
        Some("progressive") => DeliveryChoice::Progressive,
        _ => return Answer::bad("mode must be hls, hls-h264, progressive or auto\n"),
    };
    switches.set().delivery = choice;
    let mode = delivery_word(choice);
    around.log(&format!("Debug delivery mode: {mode}; {NEXT}"));
    Answer::ok(format!("Delivery mode: {mode}; {NEXT}\n"))
}

/// As `delivery` and the log have it.
pub fn delivery_word(choice: DeliveryChoice) -> &'static str {
    match choice {
        DeliveryChoice::Auto => "auto",
        DeliveryChoice::Hls => "hls",
        DeliveryChoice::HlsH264 => "hls-h264",
        DeliveryChoice::Progressive => "progressive",
        DeliveryChoice::Remux => "remux",
    }
}

pub fn packet_source(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let switches = around.switches();
    if request.method == "GET" {
        if !query.is_empty() {
            return Answer::bad("packet-source status takes no query keys\n");
        }
        let mode = switches.set().packets.word();
        let library = around.packet_library();
        return Answer::ok(format!("packet-source={mode}; {library}\n"));
    }
    let mode = query.get("mode").filter(|_| query.len() == 1);
    let Some(packets) = mode.and_then(PacketsOf::of) else {
        return Answer::bad("mode must be on, files or off\n");
    };
    let mode = packets.word();
    switches.set().packets = packets;
    around.log(&format!("Debug packet-source: {mode}; {NEXT}"));
    Answer::ok(format!("packet-source={mode}; {NEXT}\n"))
}

/// A shorter limit and a mount that hangs, to see one that never starts get to the one new plan after a failure.
pub fn start_budget(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let switches = around.switches();
    if request.method == "GET" {
        if !query.is_empty() {
            return Answer::bad(START_USAGE);
        }
        let described = switches.set().describe_start();
        return with_player(around, described, Reads::StartBudget, "mount: none\n");
    }
    let hang = |word: &str| match word {
        "none" => Some(None),
        "open" => Some(Some(Hang::Open)),
        "ready" => Some(Some(Hang::Ready)),
        _ => None,
    };
    let Some((limit, hang)) = limit_and_hang(query, hang) else {
        return Answer::bad(START_SET_USAGE);
    };
    let mut set = switches.set();
    set.start_budget_ms = limit.unwrap_or(set.start_budget_ms);
    set.hang = hang.unwrap_or(set.hang);
    let described = set.describe_start();
    drop(set);
    told(around, "Debug start budget", described)
}

/// Another limit and a seek that hangs, to see the same plan mounted again at the place and, with a second one, a new plan.
pub fn seek_watchdog(request: &Request, around: &impl Around) -> Answer {
    let query = &request.query;
    let switches = around.switches();
    if request.method == "GET" {
        if !query.is_empty() {
            return Answer::bad(SEEK_USAGE);
        }
        let described = switches.set().describe_seek();
        return with_player(around, described, Reads::SeekWatchdog, "seek: none\n");
    }
    let hang = |word: &str| match word {
        "none" => Some(false),
        "once" => Some(true),
        _ => None,
    };
    let Some((limit, hang)) = limit_and_hang(query, hang) else {
        return Answer::bad(SEEK_SET_USAGE);
    };
    let mut set = switches.set();
    set.seek_watchdog_ms = limit.unwrap_or(set.seek_watchdog_ms);
    set.seek_hangs = hang.unwrap_or(set.seek_hangs);
    let described = set.describe_seek();
    drop(set);
    told(around, "Debug seek watchdog", described)
}

/// `described`, and what the player says of it. `without`: what stands there instead.
fn with_player(around: &impl Around, described: String, what: Reads, without: &str) -> Answer {
    match around.read_player(what) {
        Ok(said) => Answer::ok(described + &said.or(without)),
        Err(refused) => refused,
    }
}

fn told(around: &impl Around, what: &str, described: String) -> Answer {
    around.log(&format!("{what}: {}", described.trim_end()));
    Answer::ok(described)
}
