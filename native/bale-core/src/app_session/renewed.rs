//! What becomes of a login that was renewed. A server may take a refresh token only once, so the new one belongs to the
//! account that asked, also when the app works with another one by then: without it that account would have to sign in again.

use std::sync::{Arc, Weak};

use super::client::{learn, secrets_of};
use super::saved_logins::{Proof, Secrets};
use super::{AppSession, moment};
use crate::saved_servers::SavedAccount;
use crate::sign_in::{Owner, Renewed, SignIn};

/// Saves what the login of a client becomes, and passes on what it hears.
pub(super) struct Keeper {
    session: Weak<AppSession>,
    sign_in: Weak<SignIn>,
    /// Shows the way to sign in again.
    host: Option<Arc<dyn Owner>>,
}

impl Keeper {
    pub fn of(session: &AppSession, sign_in: &Arc<SignIn>) -> Arc<Self> {
        Arc::new(Keeper {
            session: session.myself.clone(),
            sign_in: Arc::downgrade(sign_in),
            host: sign_in.owner(),
        })
    }
}

impl Owner for Keeper {
    fn renewed(&self, renewed: &Renewed) {
        if let (Some(session), Some(sign_in)) = (self.session.upgrade(), self.sign_in.upgrade()) {
            session.keep_renewed(&sign_in, renewed);
        }
        if let Some(host) = &self.host {
            host.renewed(renewed);
        }
    }

    fn ended(&self) {
        if let Some(host) = &self.host {
            host.ended();
        }
    }
}

impl AppSession {
    /// A failure to save fails nothing: the login is good, and it is saved again with the next renewal or profile.
    fn keep_renewed(&self, sign_in: &Arc<SignIn>, renewed: &Renewed) {
        let Some(key) = renewed.kept_as.as_deref() else {
            return;
        };
        if renewed.is_in_use && self.open_account_of(sign_in).is_some() {
            self.keep_in_use(sign_in, key, renewed);
        } else {
            self.keep_for_its_account(key, renewed);
        }
    }

    fn keep_in_use(&self, sign_in: &Arc<SignIn>, key: &str, renewed: &Renewed) {
        let is_open = || {
            let account = self.open_account_of(sign_in);
            account.is_some_and(|account| account.credential_key == key)
        };
        let latest = || secrets_of(sign_in).unwrap_or_else(|| only_tokens(renewed));
        let Ok(true) = self.logins.keep_if(key, latest, is_open) else {
            return;
        };
        if let Some(account) = self.open_account_of(sign_in) {
            let _ = (self.list).update_account(&account.id, |account| learn(account, sign_in));
        }
    }

    /// Only for an account that is still saved with the login that was renewed: somebody who signed out or in meanwhile
    /// has the last word.
    pub(super) fn keep_for_its_account(&self, key: &str, renewed: &Renewed) {
        let has_that_login = || {
            self.signed_in_account(key).is_some()
                && self.logins.refresh_token(key).as_ref() == Some(&renewed.sent)
        };
        let Ok(true) = (self.logins).keep_if(key, || only_tokens(renewed), has_that_login) else {
            return;
        };
        if let Some(account) = self.signed_in_account(key) {
            let _ = self.list.update_account(&account.id, |account| {
                account.access_token_expires_at = renewed.expires_at.and_then(moment::text);
            });
        }
        // The same account was opened again meanwhile, with the login that the server doesn't take any more.
        if let Some(open) = self.sign_in() {
            open.take_renewed(key, renewed);
        }
    }

    /// The saved account with this key, unless it has to sign in again.
    fn signed_in_account(&self, key: &str) -> Option<SavedAccount> {
        let state = self.list.state();
        let is_it = |account: &&SavedAccount| account.credential_key == key;
        let account = state.accounts.iter().find(is_it);
        account.filter(|account| !account.needs_sign_in).cloned()
    }
}

/// The proof isn't the renewal's to change.
fn only_tokens(renewed: &Renewed) -> Secrets {
    Secrets {
        refresh_token: renewed.refresh_token.clone(),
        access_token: Some(renewed.access_token.clone()),
        proof: Proof::AsBefore,
    }
}
