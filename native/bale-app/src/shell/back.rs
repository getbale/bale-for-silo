//! Back (behavior-spec BK-1 to BK-6): an open menu closes, then the page under the bar has its say, then the way goes up to
//! the bar, on to Home, and at last out of Bale.

use super::keys::{Anchor, Focus};
use super::root::{Entry, Root};
use super::tabs::Tab;
use super::{Asks, Request, Shell};

impl Shell {
    /// The page under the bar had no use for Back. `has_focus`: focus is on that page. False: there is nothing left to go
    /// back to in the shell.
    pub(super) fn go_back(&mut self, has_focus: bool) -> bool {
        let root = self.root.as_ref();
        let is_home = self.selected == Some(Tab::Home);
        // Search has gone up to its field by itself, and Requests hangs from the avatar, not from a tab.
        if root.is_some_and(|root| root.is_requests() || *root == Root::Search) {
            self.go_home();
            return true;
        }
        // A landing has gone back to its first row by itself.
        if has_focus && root.is_some_and(Root::is_landing) {
            if !is_home {
                self.go_home();
            }
            return !is_home;
        }
        // The selected tab, without its menu opening again (TvShellFocusState.kt).
        if !self.has_host_focus && self.enter_selected(true) {
            return true;
        }
        if !is_home {
            self.go_home();
            return true;
        }
        self.asks = match self.keys.focus() {
            Some(Focus::Tab(tab)) => Some(Asks::Leave(Anchor::Tab(tab))),
            Some(Focus::Avatar) => Some(Asks::Leave(Anchor::Avatar)),
            _ => None,
        };
        false
    }

    fn go_home(&mut self) {
        self.select(Tab::Home);
        let home = self.tabs.iter().position(|tab| *tab == Tab::Home);
        let is_on_tab = home.is_some_and(|home| self.enter(Anchor::Tab(home), false));
        if !is_on_tab {
            // There is no bar.
            self.ask(Request::EnterRoot { entry: Entry::Down });
        }
    }
}
