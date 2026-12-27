//! The player: how it is opened, how the next episode follows, and the way back from it.

use super::host::{Call, Host};
use super::journal::{Entry, Page};
use super::{Navigation, Screen, Step};
use crate::host::{Play, Told};

impl Navigation {
    /// Opens it over a title's page, on the file and the tracks that the page chose.
    pub(super) fn open_player(&mut self, host: &mut dyn Host, page: u64, play: Play) {
        if host.call(Call::MakePlayer { page, play }).is_done {
            self.arrive(Entry::Player);
        } else {
            self.tell(page, Told::PlayFailed);
        }
    }

    /// The host has read what a card's Play plays. The viewer can have opened a page or another profile meanwhile, which owns
    /// the next screen then: it never opens over that.
    pub(super) fn on_play_ready(&mut self, host: &dyn Host, page: u64) {
        let viewer = host.viewer();
        let is_in_shell = matches!(self.journal.current(), Some(Entry::Shell { .. }));
        let is_there = |page: &Page| page.is_for(viewer.as_ref());
        if is_in_shell
            && self.journal.is_on_screen(page)
            && self.journal.page(page).is_some_and(is_there)
        {
            self.arrive(Entry::Player);
        }
    }

    /// Its way back goes with the episode before it: the player is one entry, whatever it plays.
    pub(super) fn on_next_episode(&mut self) {
        if self.screen() == Some(Screen::Player) {
            self.is_screen_fading = true;
            self.steps.push(Step::Show {
                screen: Screen::Player,
                is_back: false,
                is_at_once: false,
            });
        }
    }

    pub(super) fn on_player_left(&mut self) {
        if self.screen() == Some(Screen::Player) && self.journal.can_go_back() {
            self.go_back();
        }
    }
}
