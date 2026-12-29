//! The TV's mode goes by the film's rate and size: a debug build's `display-match`.

use bale_core::display::{PickModeArgs, pick_mode};
use bale_core::playback_stats::labels::trimmed_number;

use super::{Display, Hdmi, Next, Step, yes};
use crate::player_host::DisplayWish;

/// The film that the display was last matched to. (`HdrDisplayController.kt` compares its size and its rate in thousandths.)
#[derive(Clone, Copy, Debug, PartialEq)]
struct Match {
    width: i64,
    height: i64,
    milli_rate: f64,
    is_hdr: bool,
}

/// The switch under way, if it is for a film. `picked`: what the log calls the mode.
#[derive(Debug)]
struct Switch {
    film: Match,
    rate: f64,
    picked: String,
}

#[derive(Debug)]
pub(super) struct Film {
    /// Otherwise only its HDR counts.
    follows: bool,
    matched: Option<Match>,
    switches: Option<Switch>,
}

impl Default for Film {
    fn default() -> Self {
        Self {
            follows: true,
            matched: None,
            switches: None,
        }
    }
}

impl Film {
    pub(super) fn forget(&mut self) {
        self.matched = None;
    }

    /// The line about what became of its switch. None: it wasn't for a film.
    pub(super) fn switched(&mut self, is_done: bool) -> Option<String> {
        let Switch { film, rate, picked } = self.switches.take()?;
        self.matched = is_done.then_some(film);
        Some(match_line(film, rate, &picked, is_done))
    }
}

impl Hdmi {
    pub fn new(follows_film: bool) -> Self {
        let mut hdmi = Self::default();
        hdmi.film.follows = follows_film;
        hdmi
    }

    pub fn match_film(&mut self, wish: DisplayWish, display: &dyn Display) -> Step {
        if !self.film.follows {
            return self.only_hdr(wish.hdr10, display);
        }
        let Some((film, rate)) = known(wish) else {
            let is_rate_known = wish.frame_rate.is_some_and(is_rate);
            let unknown = if is_rate_known {
                "video size"
            } else {
                "frame rate"
            };
            self.film.matched = None;
            let line = format!("display match: skipped (unknown {unknown})");
            // HDR doesn't depend on it.
            let (next, more) = self.only_hdr(wish.hdr10, display);
            let lines = more.map_or(line.clone(), |more| format!("{line}\n{more}"));
            return (next, Some(lines));
        };
        if self.film.matched == Some(film) {
            return (Next::Answer(true), None);
        }
        // A new request may change something even when it fails.
        self.film.matched = None;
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
            self.film.matched = Some(film);
            return (
                Next::Answer(true),
                Some(match_line(film, rate, &picked, false)),
            );
        }
        self.film.switches = Some(Switch { film, rate, picked });
        self.switch(mode, film.is_hdr)
    }

    fn only_hdr(&mut self, is_hdr: bool, display: &dyn Display) -> Step {
        if is_hdr {
            self.enable_hdr(display)
        } else {
            self.restore()
        }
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

fn match_line(film: Match, rate: f64, picked: &str, is_switched: bool) -> String {
    let (rate, switched) = (trimmed_number(rate), yes(is_switched));
    let Match { width, height, .. } = film;
    format!("display match: content={rate} {width}x{height} picked={picked} switched={switched}")
}
