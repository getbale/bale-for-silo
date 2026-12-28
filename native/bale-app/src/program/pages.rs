//! What the keys have to know of the pages on screen: which they are, and whose the focus is among them.

use crate::window::host::{Ask, Holder};

#[cfg(test)]
mod tests;

#[derive(Debug, Default)]
pub struct Pages {
    /// The page under the shell's bar or in its place, and whether it is a title's.
    page: Option<(u64, bool)>,
    reads: Holder,
}

impl Pages {
    pub fn hear(&mut self, ask: &Ask) {
        match ask {
            Ask::Attach { page, kind } if *kind != "shell" => {
                self.page = Some((*page, *kind == "title"));
            }
            Ask::Closed { page } if self.page.is_some_and(|(open, _)| open == *page) => {
                self.page = None;
            }
            Ask::Reads { whose } => self.reads = *whose,
            _ => {}
        }
    }

    pub fn reads(&self) -> Holder {
        self.reads
    }

    /// Whether the page on screen is a title's.
    pub fn is_title(&self) -> Option<bool> {
        self.page.map(|(_, is_title)| is_title)
    }
}
