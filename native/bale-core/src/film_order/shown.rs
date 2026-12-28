//! How the film runs, as the page sees it. Play and pause are the worker's to carry out, but whoever asked for one finds it
//! done at once, as the engine itself says of its own calls.

use super::watch::Runs;

#[derive(Debug, Default)]
pub struct Shown {
    runs: Runs,
    /// How many commands there were.
    asked: u64,
}

/// A play or a pause on its way to the worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked(u64);

impl Shown {
    pub fn runs(&self) -> Runs {
        self.runs
    }

    /// `has_picture`: the engine could go on without waiting when it was last looked at. Whether that changed anything.
    pub fn asks(&mut self, plays: bool, has_picture: bool) -> (Asked, bool) {
        self.asked += 1;
        let runs = match (plays, has_picture) {
            (false, _) => Runs::Paused,
            (true, true) => Runs::Playing,
            (true, false) => Runs::Buffering,
        };
        (Asked(self.asked), self.becomes(runs))
    }

    /// The worker looked at the engine after it had carried out `done`. What it saw before it knew of a newer command says
    /// nothing. Whether anything changed.
    pub fn saw(&mut self, runs: Runs, done: Asked) -> bool {
        done.0 == self.asked && self.becomes(runs)
    }

    fn becomes(&mut self, runs: Runs) -> bool {
        std::mem::replace(&mut self.runs, runs) != runs
    }
}

impl Asked {
    /// Before the first command.
    pub const NOTHING: Self = Self(0);
}
