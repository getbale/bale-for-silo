//! An account that leaves this device, or whose login the server ended.

use std::sync::Arc;

use super::client::Shown;
use super::saved_list::{ListError, active, open_account};
use super::{AppSession, SessionError};
use crate::account_calls::session::logout;
use crate::api::Stop;
use crate::api_session::ApiSession;
use crate::saved_servers::SavedAccount;
use crate::sign_in::{Saved, SignIn};

/// The saved login of an account that is gone here, which the server has to end too. No `Debug`: it is made of credentials.
struct Revocation {
    server: String,
    login: Saved,
}

/// Who left. Their servers don't know it before [`AppSession::tell_servers`].
#[must_use]
pub struct Left {
    /// How many accounts are gone, for the log.
    pub accounts: usize,
    /// The app worked with the server that is gone.
    pub was_active: bool,
    /// The open client, when it was one of them: it ends its own session.
    client: Option<Arc<ApiSession>>,
    revocations: Vec<Revocation>,
    /// Of the accounts that nobody signed out of: they are gone because their server is.
    others: Vec<Revocation>,
}

impl Left {
    /// The others that went along with their server, for whom whoever signs out needn't wait. None: there are none.
    pub fn split_off_others(&mut self) -> Option<Self> {
        let others = std::mem::take(&mut self.others);
        (!others.is_empty()).then(|| Self {
            accounts: others.len(),
            was_active: false,
            client: None,
            revocations: others,
            others: Vec::new(),
        })
    }

    /// The app works with nobody now.
    #[cfg(test)]
    pub fn ends_client(&self) -> bool {
        self.client.is_some()
    }
}

impl AppSession {
    /// Signs out of every account on this server and forgets it.
    pub fn remove_server(&self, id: &str) -> Result<Left, SessionError> {
        let state = self.list.state();
        let was_active = active(&state).is_some_and(|server| server.id == id);
        let leaving = state.accounts.iter().filter(|a| a.server_id == id);
        let revocations = self.revocations(id, leaving)?;
        // The list first: when it can't be written, every session stays usable.
        let gone = self.list.remove_server(id)?;
        let client = self.let_go(&gone);
        if was_active {
            self.disconnect();
        }
        self.forget_secrets(&gone);
        Ok(Left {
            accounts: gone.len(),
            was_active,
            client,
            revocations,
            others: Vec::new(),
        })
    }

    /// Signs out of an account that isn't open. Its server stays unless `removes_server`.
    pub fn sign_out_account(&self, id: &str, removes_server: bool) -> Result<Left, SessionError> {
        let state = self.list.state();
        let account = state.accounts.iter().find(|account| account.id == id);
        let account = account.ok_or(ListError::Refused("Saved account was not found."))?;
        let was_active = active(&state).is_some_and(|server| server.id == account.server_id);
        let revocations = self.revocations(&account.server_id, [account].into_iter())?;
        let others = if removes_server {
            let others = state.accounts.iter();
            let others = others.filter(|a| a.server_id == account.server_id && a.id != id);
            self.revocations(&account.server_id, others)?
        } else {
            Vec::new()
        };
        let gone = self.list.remove_account(id, removes_server)?;
        let client = self.let_go(&gone);
        self.forget_secrets(&gone);
        Ok(Left {
            accounts: gone.len(),
            was_active: was_active && removes_server,
            client,
            revocations,
            others,
        })
    }

    /// Signs out of the open account. Nobody knows its client any more, so nothing that comes back late is saved.
    pub fn sign_out(&self, removes_server: bool) -> Result<Left, SessionError> {
        let state = self.list.state();
        // All of them but the open one, whose client is let go below.
        let others = match active(&state) {
            Some(server) if removes_server => {
                let accounts = state.accounts.iter().filter(|a| a.server_id == server.id);
                self.revocations(&server.id, accounts)?
            }
            _ => Vec::new(),
        };
        let gone = match (open_account(&state), active(&state)) {
            (Some(account), _) => self.list.remove_account(&account.id, removes_server)?,
            (None, Some(server)) if removes_server => self.list.remove_server(&server.id)?,
            _ => Vec::new(),
        };
        let client = self.disconnect();
        self.forget_secrets(&gone);
        Ok(Left {
            accounts: gone.len(),
            was_active: removes_server,
            client,
            revocations: Vec::new(),
            others,
        })
    }

    /// The server ended this client's session. It is no sign-out: the account stays saved, and asks to sign in again. Answers
    /// whether the sign-in page has to open: false when it does already, or the app works with another client.
    pub fn expire(&self, sign_in: &Arc<SignIn>) -> Result<bool, SessionError> {
        {
            let mut open = self.open();
            let Some(client) = open.client.as_mut().filter(|c| c.is(sign_in)) else {
                return Ok(false);
            };
            if sign_in.known().is_signed_in || std::mem::replace(&mut client.is_expiring, true) {
                return Ok(false);
            }
        }
        if let Some(account) = self.open_account_of(sign_in) {
            self.list.mark_needs_sign_in(&account.id)?;
            // The server doesn't take them any more.
            self.logins.forget(&account.credential_key);
        }
        sign_in.forget();
        // Nobody acts any more, and nothing leads back.
        self.with_client(|client| {
            client.forget_closed_profile();
            client.shown = Shown::default();
        });
        Ok(true)
    }

    /// The open client, when its account is gone: nothing that it still hears is saved.
    fn let_go(&self, gone: &[SavedAccount]) -> Option<Arc<ApiSession>> {
        let account = self.with_client(|client| client.account.clone())?;
        let is_gone = |gone: &SavedAccount| account.as_ref() == Some(&gone.id);
        gone.iter().any(is_gone).then(|| self.disconnect())?
    }

    fn forget_secrets(&self, gone: &[SavedAccount]) {
        for account in gone {
            self.logins.forget(&account.credential_key);
        }
    }

    /// The saved sessions of these accounts, but for the open one, whose client ends its own.
    fn revocations<'a>(
        &self,
        server_id: &str,
        accounts: impl Iterator<Item = &'a SavedAccount>,
    ) -> Result<Vec<Revocation>, SessionError> {
        let state = self.list.state();
        let server = state.entries.iter().find(|server| server.id == server_id);
        let server = server.ok_or(ListError::Refused("Saved server was not found."))?;
        let open = self.with_client(|client| client.account.clone()).flatten();
        let mut revocations = Vec::new();
        for account in accounts {
            if open.as_ref() == Some(&account.id) || account.needs_sign_in {
                continue;
            }
            let key = &account.credential_key;
            if let Some(refresh_token) = self.logins.refresh_token(key) {
                let login = Saved {
                    refresh_token,
                    access_token: self.logins.access_token(key),
                    ..Saved::default()
                };
                revocations.push(Revocation {
                    server: server.url.clone(),
                    login,
                });
            }
        }
        Ok(revocations)
    }

    /// Tells the servers of whoever is gone, and waits for them: not for the UI thread. Answers how many didn't hear it; the
    /// session then ends there by itself one day.
    pub fn tell_servers(&self, left: Left) -> usize {
        let Left {
            client,
            revocations,
            others,
            ..
        } = left;
        std::thread::scope(|threads| {
            threads.spawn(|| client.as_deref().map(end_client));
            let all = revocations.into_iter().chain(others);
            let heard = all.map(|it| self.revoke(it));
            heard.filter(|is_heard| !is_heard).count()
        })
    }

    /// Whether the server heard it, or isn't to.
    fn revoke(&self, revocation: Revocation) -> bool {
        let Revocation { server, login } = revocation;
        // The viewer never agreed to send a login there.
        if self.list.requires_http_approval(&server) {
            return true;
        }
        let session = ApiSession::of_viewer(server, self.device.clone());
        if let Some(sign_in) = session.sign_in() {
            sign_in.restore(login);
        }
        session.with_login(&Stop::default(), logout).is_ok()
    }
}

/// Ends the session of whoever is signed in, and forgets the login. Without the network it is forgotten here only.
fn end_client(session: &ApiSession) {
    let Some(sign_in) = session.sign_in() else {
        return;
    };
    if sign_in.known().is_signed_in {
        let _ = session.with_login(&Stop::default(), logout);
    }
    sign_in.forget();
}
