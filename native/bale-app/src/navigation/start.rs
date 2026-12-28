//! The page that the servers and accounts on this Xbox lead to: at the app's start, and whenever the open account is another
//! one. Sign-in shows only when it has something to ask: an address, consent for HTTP, or a login.

use super::Navigation;
use super::host::{Call, Host, Lead};
use super::target::Target;
use crate::sign_in_page::Opens;

impl Navigation {
    /// Opens it. No page behind it can be reached any more. `chooses`: an account was just chosen on Change account, so its
    /// picker waits for a choice.
    pub(super) fn start(&mut self, host: &mut dyn Host, chooses: bool) {
        let opens = match host.call(Call::OpenPage).opens {
            Some(Lead::Account) => return self.go_on(host, chooses),
            Some(Lead::ChangeAccount) => {
                self.open_alone(host, Target::ChangeAccount { is_sample: false });
                return;
            }
            Some(Lead::Address) => Opens::Address,
            Some(Lead::Login) => Opens::Login,
            // A list that can't be read must not be replaced with an empty one, nor the logins in the vault be lost with it.
            None => Opens::UnreadableList,
        };
        self.open_alone(host, Target::sign_in(opens, chooses));
    }

    /// Somebody is signed in: Who's watching asks, also offline, and only an explicit Yes to open the last profile leads
    /// straight to Home.
    pub(super) fn go_on(&mut self, host: &mut dyn Host, chooses: bool) {
        self.forget_closed_profile_now(host);
        let profile = if chooses {
            None
        } else {
            host.call(Call::AutomaticProfile).profile
        };
        if profile.is_none() {
            host.call(Call::UseProfile { id: None });
            host.call(Call::PrepareHome);
            self.open_alone(host, Target::who_is_watching(false, None));
            return;
        }
        // A restored profile keeps the proof of its PIN (ProfileLaunchPreferences.kt Automatic).
        if host.viewer().and_then(|viewer| viewer.profile) != profile {
            host.call(Call::UseProfile { id: profile });
        }
        self.open_shell(host);
    }

    /// TvAppNavigation.kt: a refused login on any page keeps the server, and never leaves a dead page to go back to. It is no
    /// sign-out: the account stays saved, and asks to sign in again.
    pub(super) fn on_login_over(&mut self, host: &mut dyn Host) {
        self.forget_closed_profile_now(host);
        self.open_alone(host, Target::sign_in(Opens::Expired, false));
    }
}
