//! What the player does to the TV's mode: HDR10 for a film that has it, and back to what it was. A request that fails may have
//! changed something all the same, so from the first one on the mode is due to be restored, until that has worked.
//!
//! The questions of one player come one after another; each has its own state.

use bale_core::display::{PickModeArgs, pick_hdr10_mode, pick_mode};
use bale_core::models::DisplayMode;
use bale_core::playback_stats::labels::trimmed_number;

use crate::player_host::DisplayWish;

#[cfg(test)]
mod tests;

/// The TV as it can be asked. None: it says nothing.
pub trait Display {
    /// The mode it is in, and those that it has.
    fn modes(&self) -> Option<(DisplayMode, Vec<DisplayMode>)>;

    /// Whether this one of them is the mode it is in.
    fn is_current(&self, mode: usize) -> Option<bool>;

    /// Whether it shows HDR now, which a mode that could doesn't say.
    fn shows_hdr(&self) -> Option<bool>;
}

/// What is to be done next about a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// It has this answer.
    Answer(bool),
    /// Ask for one of the modes; [`Hdmi::switched`] hears of the end.
    Switch { mode: usize, is_hdr: bool },
    /// Ask for the mode that is the system's own; [`Hdmi::restored`] hears of the end.
    Restore,
}

/// A line for the log goes with some steps.
pub type Step = (Next, Option<String>);

/// The film that the display was last matched to. (`HdrDisplayController.kt` compares its size and its rate in thousandths.)
#[derive(Clone, Copy, Debug, PartialEq)]
struct Match {
    width: i64,
    height: i64,
    milli_rate: f64,
    is_hdr: bool,
}

/// What the switch under way is for.
#[derive(Debug)]
enum For {
    Hdr,
    /// `picked`: what the log calls the mode.
    Match {
        film: Match,
        rate: f64,
        picked: String,
    },
}

#[derive(Debug)]
pub struct Hdmi {
    /// Only a debug build goes by the film; others only by its HDR.
    follows_film: bool,
    is_to_restore: bool,
    matched: Option<Match>,
    switches: Option<For>,
}

impl Hdmi {
    pub fn new(follows_film: bool) -> Self {
        Self {
            follows_film,
            is_to_restore: false,
            matched: None,
            switches: None,
        }
    }

    pub fn enable_hdr(&mut self, display: &dyn Display) -> Step {
        // Read anew each time: the display may be another one since the film was planned.
        let picked = display
            .modes()
            .and_then(|(current, modes)| pick_hdr10_mode(&current, &modes));
        match picked {
            Some(mode) => {
                self.switches = Some(For::Hdr);
                self.switch(mode, true)
            }
            None => (Next::Answer(false), Some(hdr_line(false))),
        }
    }

    pub fn match_film(&mut self, wish: DisplayWish, display: &dyn Display) -> Step {
        if !self.follows_film {
            return self.only_hdr(wish.hdr10, display);
        }
        let Some((film, rate)) = known(wish) else {
            let is_rate_known = wish.frame_rate.is_some_and(is_rate);
            let unknown = if is_rate_known {
                "video size"
            } else {
                "frame rate"
            };
            self.matched = None;
            let line = format!("display match: skipped (unknown {unknown})");
            // HDR doesn't depend on it.
            let (next, more) = self.only_hdr(wish.hdr10, display);
            let lines = more.map_or(line.clone(), |more| format!("{line}\n{more}"));
            return (next, Some(lines));
        };
        if self.matched == Some(film) {
            return (Next::Answer(true), None);
        }
        // A new request may change something even when it fails.
        self.matched = None;
        let Some((mode, picked)) = pick(film, rate, display) else {
            return (
                Next::Answer(false),
                Some(match_line(film, rate, "none", false)),
            );
        };
        // It may be the right mode without HDR on, or with it.
        let is_there = display.is_current(mode) == Some(true)
            && (!film.is_hdr || display.shows_hdr() == Some(true));
        if is_there {
            self.matched = Some(film);
            return (
                Next::Answer(true),
                Some(match_line(film, rate, &picked, false)),
            );
        }
        self.switches = Some(For::Match { film, rate, picked });
        self.switch(mode, film.is_hdr)
    }

    fn only_hdr(&mut self, is_hdr: bool, display: &dyn Display) -> Step {
        if is_hdr {
            self.enable_hdr(display)
        } else {
            self.restore()
        }
    }

    fn switch(&mut self, mode: usize, is_hdr: bool) -> Step {
        self.is_to_restore = true;
        (Next::Switch { mode, is_hdr }, None)
    }

    /// What became of [`Next::Switch`]. The answer to the question, and a line for the log.
    pub fn switched(&mut self, is_done: bool) -> (bool, String) {
        let line = match self.switches.take() {
            Some(For::Match { film, rate, picked }) => {
                self.matched = is_done.then_some(film);
                match_line(film, rate, &picked, is_done)
            }
            Some(For::Hdr) | None => hdr_line(is_done),
        };
        (is_done, line)
    }

    /// Back to what it was. The answer is always yes.
    pub fn restore(&mut self) -> Step {
        self.matched = None;
        if self.is_to_restore {
            (Next::Restore, None)
        } else {
            (Next::Answer(true), None)
        }
    }

    /// What became of [`Next::Restore`]. One that failed is due again at the next end.
    pub fn restored(&mut self, is_done: bool) -> String {
        if is_done {
            self.is_to_restore = false;
        }
        format!("display HDR: restored={}", yes(is_done))
    }
}

fn is_rate(rate: f64) -> bool {
    rate.is_finite() && rate > 0.0
}

/// None: too little is known of the film.
fn known(wish: DisplayWish) -> Option<(Match, f64)> {
    let rate = wish.frame_rate.filter(|rate| is_rate(*rate))?;
    let film = Match {
        width: wish.width.filter(|width| *width > 0)?,
        height: wish.height.filter(|height| *height > 0)?,
        milli_rate: (rate * 1000.0).trunc(),
        is_hdr: wish.hdr10,
    };
    Some((film, rate))
}

/// The mode for the film, and what the log calls it.
fn pick(film: Match, rate: f64, display: &dyn Display) -> Option<(usize, String)> {
    let (current, modes) = display.modes()?;
    let args = PickModeArgs {
        current,
        modes,
        video_width: film.width,
        video_height: film.height,
        frame_rate: rate,
        requires_hdr10: film.is_hdr,
    };
    let picked = pick_mode(&args)?;
    let mode = args.modes.get(picked)?;
    let rate = trimmed_number(mode.refresh_rate);
    Some((picked, format!("{}x{}@{rate}", mode.width, mode.height)))
}

/// As .NET writes it, which the scripts read.
fn yes(is: bool) -> &'static str {
    if is { "True" } else { "False" }
}

fn hdr_line(is_done: bool) -> String {
    format!("display HDR: switched={}", yes(is_done))
}

fn match_line(film: Match, rate: f64, picked: &str, is_switched: bool) -> String {
    let (rate, switched) = (trimmed_number(rate), yes(is_switched));
    let Match { width, height, .. } = film;
    format!("display match: content={rate} {width}x{height} picked={picked} switched={switched}")
}
