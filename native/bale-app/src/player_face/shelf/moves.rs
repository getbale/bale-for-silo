//! Focus in the shelf: Left and Right walk the tabs or the row, or turn the figures' pages, and stop at the ends. Down goes
//! into the content, and Up back to its tab.

use super::{PlayerFace, Tab};
use crate::player_face::focus::Move;

/// The next one of the row that can be chosen.
fn beside(item: usize, enabled: &[bool], forward: bool) -> Option<usize> {
    if forward {
        (item + 1..enabled.len()).find(|place| enabled[*place])
    } else {
        (0..item).rev().find(|place| enabled[*place])
    }
}

fn next(place: usize, count: usize, forward: bool) -> Option<usize> {
    if forward {
        Some(place + 1).filter(|next| *next < count)
    } else {
        place.checked_sub(1)
    }
}

impl PlayerFace {
    /// Which places of the tab's row can be chosen.
    fn row(&self) -> Vec<bool> {
        match self.shelf.tab {
            Tab::Chapters => vec![true; self.chapters().len()],
            Tab::Video if !self.opened.is_debug_url => vec![true],
            _ => {
                let tracks = self.shelf.tracks().unwrap_or_default();
                tracks.iter().map(|row| row.is_enabled).collect()
            }
        }
    }

    /// The checked track, else the first that can be chosen.
    fn entry(&self, row: &[bool]) -> Option<usize> {
        let tracks = self.shelf.tracks().unwrap_or_default();
        let checked = |track: &super::TrackRow| track.is_selected && track.is_enabled;
        let checked = tracks.iter().position(checked);
        checked.or_else(|| row.iter().position(|is_enabled| *is_enabled))
    }

    pub(super) fn move_in_shelf(&mut self, key: Move) {
        self.shelf.is_outdated = true;
        let is_sideways = matches!(key, Move::Left | Move::Right);
        let forward = key == Move::Right;
        let row = self.row();
        let entry = self.entry(&row);
        let shelf = &mut self.shelf;
        if let Some(item) = shelf.item {
            if key == Move::Up {
                shelf.item = None;
            } else if is_sideways && item < row.len() {
                shelf.item = beside(item, &row, forward).or(Some(item));
            }
        } else if shelf.tab == Tab::Stats && shelf.is_on_figures {
            if key == Move::Up {
                shelf.is_on_figures = false;
            } else if is_sideways {
                let page = next(shelf.page, shelf.pages.len(), forward);
                shelf.page = page.unwrap_or(shelf.page);
            }
        } else if is_sideways {
            let at = shelf.tabs.iter().position(|tab| *tab == shelf.tab);
            if let Some(at) = at.and_then(|at| next(at, shelf.tabs.len(), forward)) {
                shelf.tab = shelf.tabs[at];
            }
        } else if key == Move::Down {
            if shelf.tab == Tab::Stats {
                shelf.is_on_figures = !shelf.pages.is_empty();
            } else {
                shelf.item = entry;
            }
        }
    }
}
