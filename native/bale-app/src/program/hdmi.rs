//! What the player does to the TV's mode: HDR10 for a film that has it, and back to what it was. A request that fails may have
//! changed something all the same, so from the first one on the mode is due to be restored, until that has worked.
//!
//! The questions of one player come one after another; each has its own state.

use bale_core::display::pick_hdr10_mode;
use bale_core::models::DisplayMode;

#[cfg(any(test, feature = "debug-probes"))]
mod matching;
#[cfg(test)]
mod tests;

/// The TV as it can be asked. None: it says nothing.
pub trait Display {
    /// The mode it is in, and those that it has.
    fn modes(&self) -> Option<(DisplayMode, Vec<DisplayMode>)>;

    /// Whether this one of them is the mode it is in.
    #[cfg(any(test, feature = "debug-probes"))]
    fn is_current(&self, mode: usize) -> Option<bool>;

    /// Whether it shows HDR now, which a mode that could doesn't say.
    #[cfg(any(test, feature = "debug-probes"))]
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

#[derive(Debug, Default)]
pub struct Hdmi {
    is_to_restore: bool,
    #[cfg(any(test, feature = "debug-probes"))]
    film: matching::Film,
}

impl Hdmi {
    pub fn enable_hdr(&mut self, display: &dyn Display) -> Step {
        // Read anew each time: the display may be another one since the film was planned.
        let picked = display
            .modes()
            .and_then(|(current, modes)| pick_hdr10_mode(&current, &modes));
        match picked {
            Some(mode) => self.switch(mode, true),
            None => (Next::Answer(false), Some(hdr_line(false))),
        }
    }

    fn switch(&mut self, mode: usize, is_hdr: bool) -> Step {
        self.is_to_restore = true;
        (Next::Switch { mode, is_hdr }, None)
    }

    /// What became of [`Next::Switch`]. The answer to the question, and a line for the log.
    pub fn switched(&mut self, is_done: bool) -> (bool, String) {
        #[cfg(any(test, feature = "debug-probes"))]
        if let Some(line) = self.film.switched(is_done) {
            return (is_done, line);
        }
        (is_done, hdr_line(is_done))
    }

    /// Back to what it was. The answer is always yes.
    pub fn restore(&mut self) -> Step {
        #[cfg(any(test, feature = "debug-probes"))]
        self.film.forget();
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

/// With a capital, as the scripts read it.
fn yes(is: bool) -> &'static str {
    if is { "True" } else { "False" }
}

fn hdr_line(is_done: bool) -> String {
    format!("display HDR: switched={}", yes(is_done))
}
