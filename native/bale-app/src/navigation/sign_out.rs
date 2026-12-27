//! Signing out of the open account, and staying after a question.

use super::host::{Call, Host};
use super::journal::Entry;
use super::{Navigation, Screen, Step};
use crate::host::Told;
use crate::shell::root::Entry as RootEntry;

impl Navigation {
    /// The question is answered: the page that asked is still on screen, or the question had gone with it.
    pub(super) fn on_sign_out(&mut self, host: &mut dyn Host, removes_server: Option<bool>) {
        let Some(removes_server) = removes_server else {
            return self.stays();
        };
        let asker = match self.screen() {
            Some(Screen::Shell { shell, .. }) => shell,
            Some(Screen::Page(page)) => page,
            _ => return,
        };
        let viewer = host.viewer();
        let is_for_viewer = |page: u64| {
            let page = self.journal.page(page);
            page.is_some_and(|page| page.is_for(viewer.as_ref()))
        };
        if self.signs_out.is_some() || !is_for_viewer(asker) {
            return;
        }
        self.signs_out = Some(asker);
        self.tell(asker, Told::SigningOut);
        self.call_later(Call::SignOut { removes_server });
    }

    /// TvAppNavigation.kt: a server that is kept asks to sign in, and after one that was removed comes the next that is left.
    pub(super) fn on_signed_out(&mut self, host: &mut dyn Host) {
        if self.signs_out.take().is_some() && host.viewer().is_none() {
            self.start(host, false);
        }
    }

    /// The viewer said no to a question, and focus is where it was.
    pub(super) fn stays(&mut self) {
        match self.journal.current() {
            Some(Entry::Shell { shell, .. }) => {
                let shell = shell.id;
                self.tell(shell, Told::Stays);
            }
            Some(Entry::Page(page)) => {
                let (page, entry) = (page.id, RootEntry::Restore);
                self.steps.push(Step::Enter { page, entry });
            }
            Some(Entry::Player) | None => {}
        }
    }
}
