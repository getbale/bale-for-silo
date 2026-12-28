//! Back, wherever it comes from (behavior-spec BK-1): first what lies over the page, then the page, then the page before, and
//! at the end the question whether to leave Bale.

use super::host::{Call, Host, Taken, Taker};
use super::journal::Entry;
use super::target::Target;
use super::{Navigation, Screen, Step};

impl Navigation {
    /// The viewer pressed Back. False: nothing had a use for it, and nothing could ask: Bale closes.
    pub fn back(&mut self, host: &mut dyn Host) -> (bool, Vec<Step>) {
        let is_taken = self.takes_back(host);
        (is_taken, self.finish(host))
    }

    fn takes_back(&mut self, host: &mut dyn Host) -> bool {
        if self.drops_key(true) {
            return true;
        }
        if host.takes_back(Taker::Layer) == Taken::Yes || self.screen_takes_back(host) {
            return true;
        }
        // Never into sign-in: once somebody is signed in, Back from Home leaves Bale.
        let leads_to_sign_in = |entry: &Entry| {
            let page = entry.page();
            page.is_some_and(|page| matches!(page.target, Target::SignIn { .. }))
        };
        if self
            .journal
            .below()
            .is_some_and(|below| !leads_to_sign_in(below))
        {
            self.go_back();
            return true;
        }
        matches!(self.screen(), Some(Screen::Shell { .. })) && host.call(Call::AskToLeave).is_done
    }

    fn screen_takes_back(&mut self, host: &mut dyn Host) -> bool {
        match self.screen() {
            Some(Screen::Player) => host.takes_back(Taker::Player) == Taken::Yes,
            Some(Screen::Page(page)) => self.page_takes_back(host, page),
            Some(Screen::Shell { shell, under }) => {
                host.takes_back(Taker::Menu(shell)) == Taken::Yes
                    || under.is_some_and(|page| self.page_takes_back(host, page))
                    || host.takes_back(Taker::Bar(shell)) == Taken::Yes
            }
            None => false,
        }
    }

    fn page_takes_back(&mut self, host: &mut dyn Host, id: u64) -> bool {
        match host.takes_back(Taker::Page(id)) {
            Taken::Yes => return true,
            Taken::No => return false,
            Taken::IsNotDrawn => {}
        }
        // There is nothing behind these, or it isn't the page before: also when they couldn't be drawn, the way out is theirs.
        match self.target(id) {
            Some(Target::Profiles { .. }) => self.leave_profiles(host, id),
            Some(target) if target.is_nobodys() => self.leave_page(host, id),
            _ => return false,
        }
        true
    }

    /// The page itself wants to go back to what it was opened from.
    pub(super) fn leave_page(&mut self, host: &mut dyn Host, id: u64) {
        let Some(page) = self.journal.page(id) else {
            return;
        };
        let is_for_viewer = page.is_for(host.viewer().as_ref());
        match &page.target {
            Target::Accounts { .. } => self.leave_accounts(host),
            target if target.is_nobodys() => self.leave_unsigned_page(host),
            _ if self.journal.can_go_back() => self.go_back(),
            // A page of the profiles leads to Who's watching when there is nothing behind it.
            target if target.has_own_bar() && !target.is_sample() && is_for_viewer => {
                self.open_alone(host, Target::who_is_watching(false, None));
            }
            _ => {}
        }
    }
}
