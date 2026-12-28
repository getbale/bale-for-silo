//! What the debug server changes of the next films' decoders, picture and frames: `ffmpeg-tune`, `rav1g-tune`, `av1-decoder`,
//! `av1-claim`, `display-match`, `hdr`, `frame-log`, `engine-events`, `engine-target` and `output-depth`. In memory only, and as
//! in a viewer's build at first. An attempt reads them once, as it begins; those of the picture hold for the next film.

use std::sync::{Mutex, MutexGuard, PoisonError};

use bale_core::engine_output::Ceiling;
use bale_core::film_opening::overrides::ForcedTarget;

use super::Around;
use super::answer::{Answer, FAILED};
use super::av1::Av1Claim;
use super::ffmpeg_tune::{FfmpegTune, on_off};
use super::rav1g_tune::Rav1gTune;
use super::request::Request;
use crate::player_host::debug::Settings;

const NEXT: &str = "applies to the next playback attempt";

#[derive(Debug, Default)]
pub struct FilmSwitches(Mutex<Set>);

#[derive(Clone, Debug, Default)]
pub struct Set {
    pub ffmpeg: FfmpegTune,
    pub rav1g: Rav1gTune,
    pub uses_dav1d: bool,
    pub av1_claim: Av1Claim,
    /// HDMI goes by the film's rate.
    matches_display: bool,
    /// The display counts as one with HDR10, and still gets a picture without.
    pretends_hdr: bool,
    /// The log has a line for each frame.
    logs_frames: bool,
    /// The log has what the engine says, but for its clock. bale_gpu knows it too, and an open film's engine goes by it at once.
    logs_engine_events: bool,
    /// `gpu-timing`: the statistics have the time of the tone map's stage. bale_gpu knows it too.
    pub times_stage: bool,
    target: EngineTarget,
    depth: Ceiling,
}

/// `engine-target`: the engine's surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum EngineTarget {
    /// By the film and the display.
    #[default]
    Auto,
    Bgra,
    Fp16,
    Rgb10,
}

impl EngineTarget {
    fn read(word: &str) -> Option<Self> {
        match word {
            "auto" | "default" => Some(Self::Auto),
            "bgra" => Some(Self::Bgra),
            "fp16" => Some(Self::Fp16),
            "rgb10" => Some(Self::Rgb10),
            _ => None,
        }
    }

    /// Its name, and bale_gpu's number for it.
    fn named(self) -> (&'static str, Option<u32>) {
        match self {
            Self::Auto => ("auto", None),
            Self::Bgra => ("bgra", Some(0)),
            Self::Fp16 => ("fp16", Some(1)),
            Self::Rgb10 => ("rgb10", Some(2)),
        }
    }
}

impl FilmSwitches {
    fn lock(&self) -> MutexGuard<'_, Set> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn read<T>(&self, read: impl FnOnce(&Set) -> T) -> T {
        read(&self.lock())
    }

    pub fn set(&self, set: impl FnOnce(&mut Set)) {
        set(&mut self.lock());
    }

    /// Err: nothing changed.
    pub fn change<E>(&self, change: impl FnOnce(&mut Set) -> Result<(), E>) -> Result<(), E> {
        change(&mut self.lock())
    }

    /// For an attempt that begins.
    pub fn put_into(&self, settings: &mut Settings) {
        let set = self.lock();
        settings.matches_frame_rate = set.matches_display;
        let claims = &mut settings.claims;
        claims.av1_max_height = set.av1_claim.max_height();
        claims.claims_4k_with_dav1d = set.av1_claim == Av1Claim::UhdWithDav1d;
        let decoder = if set.uses_dav1d { "dav1d" } else { "rav1g" };
        decoder.clone_into(&mut claims.av1_decoder);
        claims.has_display_output = set.rav1g.has_display_output();
        claims.pretends_hdr = set.pretends_hdr;
        settings.tuning.frame_log = set.logs_frames;
        set.ffmpeg.put_into(settings);
        let overrides = &mut settings.overrides;
        overrides.rav1g = set.rav1g.options();
        overrides.output_depth = set.depth;
        let (name, code) = set.target.named();
        let name = name.to_owned();
        overrides.engine_target = code.map(|code| ForcedTarget { code, name });
    }
}

// ---- The commands

/// The one key of a command that sets something: its value, if there is no other.
fn only<'a>(request: &'a Request, key: &str) -> Option<&'a str> {
    let query = &request.query;
    query.get(key).filter(|_| query.len() == 1)
}

fn on_or_off(word: &str) -> Option<bool> {
    match word {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

pub fn display_match(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    if request.method == "POST" {
        let Some(is_on) = only(request, "mode").and_then(on_or_off) else {
            return Answer::bad("mode must be on or off\n");
        };
        films.set(|set| set.matches_display = is_on);
        around.log(&format!("Debug display match: {}; {NEXT}", on_off(is_on)));
    }
    let mode = on_off(films.read(|set| set.matches_display));
    Answer::ok(format!("Display match: {mode}; {NEXT}\n"))
}

pub fn hdr(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    let word = |pretends| if pretends { "pretend" } else { "off" };
    if request.method == "POST" {
        let pretends = match request.query.get("mode") {
            Some("pretend") => true,
            Some("off") => false,
            _ => return Answer::bad("mode must be pretend or off\n"),
        };
        films.set(|set| set.pretends_hdr = pretends);
        around.log(&format!("Debug HDR mode: {}; {NEXT}", word(pretends)));
    }
    let mode = word(films.read(|set| set.pretends_hdr));
    Answer::ok(format!("HDR mode: {mode}; {NEXT}\n"))
}

pub fn frame_log(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    if request.method == "POST" {
        let Some(is_on) = only(request, "mode").and_then(on_or_off) else {
            return Answer::bad("mode must be on or off\n");
        };
        films.set(|set| set.logs_frames = is_on);
        around.log(&format!("Debug frame log: {}; {NEXT}", on_off(is_on)));
    } else if !request.query.is_empty() {
        return Answer::bad("usage: GET /frame-log or POST /frame-log?mode={on|off}\n");
    }
    let mode = on_off(films.read(|set| set.logs_frames));
    Answer::ok(format!("frame-log={mode}\n"))
}

pub fn engine_events(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    if !request.query.is_empty() {
        let is_on = match only(request, "on") {
            Some("1") => true,
            Some("0") => false,
            _ => return Answer::bad("usage: GET /engine-events[?on=1|0]\n"),
        };
        if let Err(why) = around.media().log_engine_events(is_on) {
            let code = why.code();
            return Answer::text(FAILED, format!("engine-events failed hr=0x{code:08X}\n"));
        }
        films.set(|set| set.logs_engine_events = is_on);
        around.log(&format!("Debug engine-events: {}", on_off(is_on)));
    }
    let word = on_off(films.read(|set| set.logs_engine_events));
    Answer::ok(format!("engine-events={word}\n"))
}

pub fn engine_target(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    if request.method == "POST" {
        let Some(target) = only(request, "mode").and_then(EngineTarget::read) else {
            return Answer::bad("mode must be bgra, rgb10 or fp16\n");
        };
        films.set(|set| set.target = target);
        around.log(&format!(
            "Debug engine target: {}; applies to the next engine playback attempt",
            target.named().0
        ));
    } else if !request.query.is_empty() {
        return Answer::bad(
            "usage: GET /engine-target or POST /engine-target?mode={auto|bgra|rgb10|fp16}\n",
        );
    }
    let (mode, _) = films.read(|set| set.target).named();
    Answer::ok(format!("engine-target={mode}\n"))
}

/// The most bits a colour has on its way out: the display's, or the film's own for a comparison.
pub fn output_depth(request: &Request, around: &impl Around) -> Answer {
    let films = around.media().film_switches();
    let word = |depth| match depth {
        Ceiling::Display => "display",
        Ceiling::Source => "source",
    };
    if request.method == "POST" {
        let depth = match only(request, "mode") {
            Some("display") => Ceiling::Display,
            Some("source") => Ceiling::Source,
            _ => return Answer::bad("mode must be display or source\n"),
        };
        films.set(|set| set.depth = depth);
        around.log(&format!(
            "Debug output depth: {}; applies to the next engine mount",
            word(depth)
        ));
    } else if !request.query.is_empty() {
        return Answer::bad(
            "usage: GET /output-depth or POST /output-depth?mode={display|source}\n",
        );
    }
    let mode = word(films.read(|set| set.depth));
    Answer::ok(format!("output-depth={mode}\n"))
}
