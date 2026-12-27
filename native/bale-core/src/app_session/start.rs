//! What the app opens on: at its start, and whenever the open account is another one.

use serde::Serialize;

use super::saved_list::{active, open_account};
use super::{AppSession, SessionError, moment};
use crate::app_storage::device;
use crate::saved_servers::AccountRoute;
use crate::sign_in::Saved;

/// A saved login that the next client takes over. No `Debug`: it is made of credentials.
pub(super) struct Prepared {
    pub server: String,
    pub login: Saved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "page", rename_all = "snake_case")]
pub enum Opens {
    /// The viewer chooses an account.
    ChangeAccount,
    /// There is no server: its address is asked for.
    Address,
    /// Nobody is signed in on the server.
    Login,
    /// A client for this server. [`AppSession::connect`] signs it in with the saved login.
    Account {
        server: String,
        /// The profile that opens without a question, as the host shows it.
        profile: Option<Remembered>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Remembered {
    pub name: Option<String>,
    /// Its picture's address.
    pub picture: Option<String>,
}

impl AppSession {
    /// The page to open now. The first answer counts as the app's start, where a viewer who is asked every time chooses the
    /// account first, when there are several.
    pub fn open_page(&self) -> Result<Opens, SessionError> {
        let is_start = !std::mem::replace(&mut self.open().has_started, true);
        let asks_who = is_start && !device::opens_last_profile(self.stores)?;
        let has_session = |key: &str| self.logins.has_session(key);
        let route = (self.list).route(asks_who, |account| has_session(&account.credential_key));
        let state = self.list.state();
        Ok(match (route, active(&state)) {
            (AccountRoute::ChangeAccount, _) => Opens::ChangeAccount,
            (AccountRoute::ServerEntry, _) | (_, None) => Opens::Address,
            (_, Some(server)) => self.open_saved(&server.url)?.unwrap_or(Opens::Login),
        })
    }

    /// Goes on as the open account of this server. None: it has no login that still counts, or the viewer has not agreed to
    /// use the server without encryption; the login is then kept, and not sent.
    pub fn open_saved(&self, server: &str) -> Result<Option<Opens>, SessionError> {
        self.open().prepared = None;
        if self.list.requires_http_approval(server) {
            return Ok(None);
        }
        let state = self.list.state();
        let Some(account) = open_account(&state).filter(|account| !account.needs_sign_in) else {
            return Ok(None);
        };
        let key = &account.credential_key;
        let Some(refresh_token) = self.logins.refresh_token(key) else {
            return Ok(None);
        };
        let remembered = account.profile_id.clone();
        let remembered = remembered.filter(|profile| !profile.trim().is_empty());
        let opens_last = device::opens_last_profile(self.stores)?;
        let profile = remembered.filter(|_| opens_last);
        let ends = account.access_token_expires_at.as_deref();
        let login = Saved {
            refresh_token,
            access_token: self.logins.access_token(key),
            expires_at: ends.and_then(moment::milliseconds),
            proof: (profile.as_ref()).and_then(|_| self.logins.profile_proof(key)),
            kept_as: Some(key.clone()),
            profile: profile.clone(),
        };
        let server = crate::saved_servers::to_base_url(server);
        self.open().prepared = Some(Prepared {
            server: server.clone(),
            login,
        });
        let profile = profile.map(|_| Remembered {
            name: account.profile_name.clone(),
            picture: account.profile_avatar.clone(),
        });
        Ok(Some(Opens::Account { server, profile }))
    }
}
