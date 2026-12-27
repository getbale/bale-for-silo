//! An account that leaves this device, or whose login the server ended.

use std::sync::Arc;

use serde::Serialize;

use super::saved_list::{ListError, active, open_account};
use super::{AppSession, SessionError, lock};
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

/// What [`AppSession::revoke`] still has to do.
#[derive(Default)]
pub(super) struct Revocations {
    last: u64,
    waiting: Vec<(u64, Vec<Revocation>)>,
}

/// What the host does after somebody left.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Left {
    /// How many accounts are gone, for the log.
    pub accounts: usize,
    /// The app worked with the server that is gone.
    pub was_active: bool,
    /// The open client was one of them: the host ends its session on the server, and closes it.
    pub ends_client: bool,
    /// For [`AppSession::revoke`].
    pub ticket: u64,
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
        let ends_client = self.let_go(&gone);
        if was_active {
            self.disconnect();
        }
        self.forget_secrets(&gone);
        Ok(Left {
            accounts: gone.len(),
            was_active,
            ends_client,
            ticket: self.queue(revocations),
        })
    }

    /// Signs out of an account that isn't open. Its server stays unless `removes_server`.
    pub fn sign_out_account(&self, id: &str, removes_server: bool) -> Result<Left, SessionError> {
        let state = self.list.state();
        let account = state.accounts.iter().find(|account| account.id == id);
        let account = account.ok_or(ListError::Refused("Saved account was not found."))?;
        let was_active = active(&state).is_some_and(|server| server.id == account.server_id);
        let revocations = self.revocations(&account.server_id, [account].into_iter())?;
        let gone = self.list.remove_account(id, removes_server)?;
        let ends_client = self.let_go(&gone);
        self.forget_secrets(&gone);
        Ok(Left {
            accounts: gone.len(),
            was_active: was_active && removes_server,
            ends_client,
            ticket: self.queue(revocations),
        })
    }

    /// Signs out of the open account. The host ends the session on the server afterwards, with the client it still has:
    /// here nobody knows the client any more, so nothing that comes back late is saved.
    pub fn sign_out(&self, removes_server: bool) -> Result<Left, SessionError> {
        let state = self.list.state();
        let gone = match (open_account(&state), active(&state)) {
            (Some(account), _) => self.list.remove_account(&account.id, removes_server)?,
            (None, Some(server)) if removes_server => self.list.remove_server(&server.id)?,
            _ => Vec::new(),
        };
        let ends_client = self.sign_in().is_some();
        self.disconnect();
        self.forget_secrets(&gone);
        Ok(Left {
            accounts: gone.len(),
            was_active: removes_server,
            ends_client,
            ticket: 0,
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
        Ok(true)
    }

    /// The open client, when its account is gone: nothing that it still hears is saved.
    fn let_go(&self, gone: &[SavedAccount]) -> bool {
        let client = {
            let mut open = self.open();
            open.client.take_if(|client| {
                gone.iter()
                    .any(|account| client.account.as_ref() == Some(&account.id))
            })
        };
        let Some(client) = client else {
            return false;
        };
        client.reachability.end();
        true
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
        let open = (self.open().client.as_ref()).and_then(|client| client.account.clone());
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

    fn queue(&self, revocations: Vec<Revocation>) -> u64 {
        let mut queue = lock(&self.revocations);
        queue.last += 1;
        let ticket = queue.last;
        queue.waiting.push((ticket, revocations));
        ticket
    }

    /// Tells the servers of the accounts that are gone, one after the other, and waits for them: not for the UI thread.
    /// Answers how many didn't hear it; the session then ends there by itself one day.
    pub fn revoke(&self, ticket: u64) -> usize {
        let revocations = {
            let mut queue = lock(&self.revocations);
            let at = queue
                .waiting
                .iter()
                .position(|(waiting, _)| *waiting == ticket);
            at.map(|at| queue.waiting.swap_remove(at).1)
        };
        let mut unheard = 0;
        for Revocation { server, login } in revocations.unwrap_or_default() {
            // The viewer never agreed to send a login there.
            if self.list.requires_http_approval(&server) {
                continue;
            }
            let session = ApiSession::of_viewer(server, self.device.clone());
            if let Some(sign_in) = session.sign_in() {
                sign_in.restore(login);
            }
            if session.with_login(&Stop::default(), logout).is_err() {
                unheard += 1;
            }
        }
        unheard
    }
}
