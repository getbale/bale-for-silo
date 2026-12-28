//! Whether anything can be drawn at all, and what is to be told when it can't (behavior-spec ST-6): the program says so itself,
//! with a Retry. A page that only can't be drawn itself tells it in its own place.

use std::collections::BTreeSet;

#[cfg(test)]
mod tests;

/// What the program says then (ui-pages B.2 item 4).
pub const HEADING: &str = "This page couldn't open";
pub const RETRY: &str = "Retry";

/// What is to be done about the window's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Nothing,
    /// Open the window's drawing, and its first page.
    Open,
    Resize,
    /// Open again what can't be drawn.
    OpenAgain,
}

#[derive(Debug, Default)]
pub struct Drawing {
    has_started: bool,
    is_open: bool,
    /// The pages that can't be drawn. None: nothing can.
    undrawn: BTreeSet<Option<u64>>,
}

impl Drawing {
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// The viewer has to be told that nothing can be drawn.
    pub fn has_failed(&self) -> bool {
        !self.undrawn.is_empty()
    }

    /// The program begins. Without a size, the first page waits for one.
    pub fn start(&mut self, has_size: bool) -> Do {
        if std::mem::replace(&mut self.has_started, true) || !has_size {
            return Do::Nothing;
        }
        Do::Open
    }

    /// The window has a size, or another one.
    pub fn resized(&self) -> Do {
        if self.is_open {
            Do::Resize
        } else if self.has_started && !self.has_failed() {
            Do::Open
        } else {
            Do::Nothing
        }
    }

    /// What became of [`Do::Open`].
    pub fn opened(&mut self, is_open: bool) {
        self.is_open = is_open;
        if !is_open {
            self.undrawn.insert(None);
        }
    }

    /// None: it isn't about one page.
    pub fn cannot_draw(&mut self, page: Option<u64>) {
        self.undrawn.insert(page);
    }

    /// This page left the screen, or it is about to open again.
    pub fn is_not_undrawn(&mut self, page: u64) {
        self.undrawn.remove(&None);
        self.undrawn.remove(&Some(page));
    }

    /// The viewer chose Retry.
    pub fn retry(&mut self) -> Do {
        self.undrawn.clear();
        if self.is_open {
            Do::OpenAgain
        } else {
            Do::Open
        }
    }
}
