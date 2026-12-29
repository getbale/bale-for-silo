//! What a page about the servers and accounts on this Xbox asks for: another account, a sign-out, a server that goes.

use super::Navigation;
use super::host::{Call, Host};
use super::journal::Entry;
use super::target::Target;
use crate::host::Request;
use crate::sign_in_page::{Opens, Sample};

impl Navigation {
    pub(super) fn on_account_request(&mut self, host: &mut dyn Host, id: u64, request: Request) {
        let Some(target) = self.target(id).filter(|target| target.is_nobodys()) else {
            return;
        };
        let is_sample = target.is_sample();
        match request {
            Request::OpenAccount { account } => self.open_account(host, id, account, is_sample),
            Request::AddAccount { server } => {
                self.sign_in(host, id, Some(server), None, is_sample);
            }
            Request::SignInAgain { account } => {
                self.sign_in(host, id, None, Some(account), is_sample);
            }
            Request::SignOutAccount {
                account,
                removes_server,
            } => {
                self.signs_out = Some(id);
                self.call_later(Call::SignOutAccount {
                    account,
                    removes_server,
                    is_sample,
                });
            }
            Request::RemoveServer { server } => {
                let removed = host.call(Call::RemoveServer { server, is_sample });
                if removed.is_done && removed.was_open && !is_sample {
                    self.start(host, false);
                } else {
                    self.accounts_changed(id, removed.is_done, is_sample);
                }
            }
            // What is open stays open until the new server has answered and, for HTTP, the viewer has agreed.
            Request::AddServer => {
                let sample = is_sample.then(Sample::of_address).flatten();
                self.open_sign_in(host, Opens::Address, sample);
            }
            Request::LeaveApp => self.leave_unsigned_page(host),
            _ => {}
        }
    }

    /// Opens a saved account, whose picker waits for a choice.
    fn open_account(&mut self, host: &mut dyn Host, id: u64, account: String, is_sample: bool) {
        let is_open = Call::IsOpenAccount {
            account: account.clone(),
            is_sample,
        };
        if !is_sample && host.viewer().is_some() && host.call(is_open).is_done {
            // AppRouter+Accounts.swift showCurrentAccountPicker: the picker that opened this page is still there.
            if self.journal.below().is_some_and(Entry::is_who_is_watching) {
                self.go_back();
            } else {
                self.switch_profile(host, false);
            }
            return;
        }
        if !self.switch_to(host, id, None, Some(account), is_sample) {
            return;
        }
        if is_sample {
            self.accounts_changed(id, true, true);
        } else {
            // Everything behind belonged to the old account.
            self.start(host, true);
        }
    }

    /// Makes this account the open one of its server, or none of them. False: the page is told that it failed.
    fn switch_to(
        &mut self,
        host: &mut dyn Host,
        id: u64,
        server: Option<String>,
        account: Option<String>,
        is_sample: bool,
    ) -> bool {
        // On Change account the open one stays open, also when its login is over.
        let keeps_open = matches!(self.target(id), Some(Target::ChangeAccount { .. }));
        if keeps_open && let Some(account) = account.clone() {
            let is_open = Call::IsOpenAccount { account, is_sample };
            if host.call(is_open).is_done {
                return true;
            }
        }
        let switch = Call::SwitchAccount {
            server,
            account,
            is_sample,
        };
        let is_done = host.call(switch).is_done;
        if !is_done {
            self.accounts_changed(id, false, is_sample);
        }
        is_done
    }

    /// Opens the server with this account, or with none for a new one, and the sign-in there.
    fn sign_in(
        &mut self,
        host: &mut dyn Host,
        id: u64,
        server: Option<String>,
        account: Option<String>,
        is_sample: bool,
    ) {
        if is_sample {
            // The made-up Change account opens every saved account the same way.
            let is_choice = matches!(self.target(id), Some(Target::ChangeAccount { .. }));
            match account {
                Some(account) if is_choice => self.open_account(host, id, account, true),
                _ => self.open_sign_in(host, Opens::Address, Sample::of_code()),
            }
            return;
        }
        if self.switch_to(host, id, server, account, false) {
            // The pages behind this one belonged to the old account.
            self.journal.forget_what_is_behind();
            self.open_sign_in(host, Opens::Account, None);
        }
    }

    fn open_sign_in(&mut self, host: &mut dyn Host, opens: Opens, sample: Option<Sample>) {
        let target = Target::SignIn {
            opens,
            chooses: false,
            sample,
        };
        self.open(host, target, None);
    }

    pub(super) fn on_account_signed_out(
        &mut self,
        host: &mut dyn Host,
        is_done: bool,
        was_open: bool,
    ) {
        let Some(id) = self.signs_out.take() else {
            // The viewer has left the page meanwhile.
            return;
        };
        let is_sample = self.target(id).is_some_and(Target::is_sample);
        if is_done && was_open && !is_sample {
            self.start(host, false);
        } else {
            self.accounts_changed(id, is_done, is_sample);
        }
    }

    pub(super) fn accounts_changed(&mut self, page: u64, is_done: bool, is_sample: bool) {
        self.call_later(Call::AccountsChanged {
            page,
            is_done,
            is_sample,
        });
    }

    // ---- Back

    /// Back from Accounts. A change there that left nobody signed in leads to what opens next, not to the old pages
    /// (TvAppNavigation.kt).
    pub(super) fn leave_accounts(&mut self, host: &mut dyn Host) {
        if self.is_sample_on_screen() && self.close_previews(host, false) {
            return;
        }
        if self.journal.can_go_back() && host.viewer().is_some() {
            self.go_back();
        } else {
            self.start(host, false);
        }
    }

    /// Back from Change account or sign-in, which can both be the first page of all.
    pub(super) fn leave_unsigned_page(&mut self, host: &mut dyn Host) {
        if self.is_sample_on_screen() && self.close_previews(host, false) {
            return;
        }
        if self.journal.can_go_back() {
            self.go_back();
        } else {
            self.call_later(Call::AskToLeave);
        }
    }

    fn is_sample_on_screen(&self) -> bool {
        self.page_on_screen()
            .is_some_and(|page| page.target.is_sample())
    }

    /// Leaves the debug server's page with made-up content, or all of them, for what was on screen before. False: there is
    /// none, or nothing to go to.
    pub(super) fn close_previews(&mut self, host: &mut dyn Host, all: bool) -> bool {
        let Some(page) = self.page_on_screen().filter(|page| page.target.is_sample()) else {
            return false;
        };
        if !self.journal.can_go_back() {
            // Made-up profiles never choose, open or save a real one, even with nothing behind them.
            if page.target.is_sample_household() {
                return false;
            }
            self.go_on(host, false);
            return true;
        }
        self.go_back();
        while all && self.is_sample_on_screen() && self.close_previews(host, false) {}
        true
    }
}
