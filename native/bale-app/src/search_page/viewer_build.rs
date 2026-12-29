//! What a viewer's build has in the place of sample.rs: nothing is made up.

use super::{Event, SearchPage, Step};

impl SearchPage {
    /// Who may request titles on this page. `viewer`: what the session says of it.
    pub(super) fn requester(&self, viewer: Option<u64>) -> Option<u64> {
        viewer
    }

    pub(super) fn take_steps(&mut self) -> Vec<Step> {
        std::mem::take(&mut self.steps)
    }
}

pub(super) fn unwrapped(event: Event) -> Event {
    event
}
