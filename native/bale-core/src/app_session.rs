//! The app's session: the saved servers and accounts, the server that the app works with, and whoever is signed in there.
//! It says what changed and which page has to open; the pages themselves are the host's.
//!
//! What ends for an account ends in one order, so that a failure in between leaves nothing half done: first the list without
//! it is written, then its client is let go, then its secrets are forgotten, and only then the server hears of it.
//!
//! Nothing here is for a log or an error text: addresses, names and logins are private.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use serde::Serialize;

use crate::app_storage::{StoreError, Stores};
use crate::saved_servers::{SavedAccount, SavedServerState, to_base_url};
use crate::sign_in::{Headers, SignIn};

mod calls;
mod client;
mod counts;
pub mod handover;
mod leaving;
pub mod moment;
#[cfg(feature = "debug-probes")]
mod preview;
mod reachability;
mod renewed;
pub mod saved_list;
mod saved_logins;
mod start;

pub use calls::{call, here};
pub use client::Shown;
pub use reachability::Reached;

use client::Client;
use leaving::Revocations;
use saved_list::{ListError, SavedList, active, open_account};
use saved_logins::SavedLogins;
use start::Prepared;

/// Something that the host has to look at again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum News {
    /// The saved servers and accounts.
    List = 1,
    /// Whether the server can be reached.
    Reachability = 2,
    /// The server said which version it is, or that nobody knows.
    ServerVersion = 3,
    /// The device joined another network.
    Network = 4,
}

/// Runs on any thread, and only passes it on.
pub type Hear = Box<dyn Fn(News) + Send + Sync>;

/// Why a change of the session didn't happen, or not wholly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionError {
    List(ListError),
    Store(StoreError),
    /// Nobody is signed in, or somebody else than the change is for.
    NotOpen,
}

impl From<ListError> for SessionError {
    fn from(error: ListError) -> Self {
        Self::List(error)
    }
}

impl From<StoreError> for SessionError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, text: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::List(error) => error.fmt(text),
            Self::Store(error) => write!(text, "a store of this device refused, 0x{:08X}", error.0),
            Self::NotOpen => text.write_str("The sign-in client is no longer current."),
        }
    }
}

pub struct AppSession {
    stores: &'static Stores,
    pub list: SavedList,
    logins: SavedLogins,
    /// What every request says of this app and this device.
    device: Headers,
    /// Never held while a store or the server is asked: the UI thread waits for it.
    open: Mutex<Open>,
    revocations: Mutex<Revocations>,
    hear: OnceLock<Hear>,
    /// For the questions that no page of the host waits for.
    myself: std::sync::Weak<AppSession>,
}

struct Open {
    client: Option<Client>,
    is_on_screen: bool,
    /// The app's first page was chosen: only then the viewer may be asked who is watching.
    has_started: bool,
    /// The saved login that the next client takes over.
    prepared: Option<Prepared>,
}

impl Default for Open {
    fn default() -> Self {
        Open {
            client: None,
            // The app starts on screen, and is told only when that changes.
            is_on_screen: true,
            has_started: false,
            prepared: None,
        }
    }
}

/// What the host shows of it.
#[derive(Serialize)]
pub struct Known {
    /// The server doesn't answer.
    pub is_unreachable: bool,
    /// What the server says it runs, for logs only.
    pub server_version: Option<String>,
}

impl AppSession {
    pub fn new(stores: &'static Stores, list: SavedList, device: Headers) -> Arc<Self> {
        Arc::new_cyclic(|myself: &std::sync::Weak<AppSession>| {
            let host = myself.clone();
            list.on_change(Box::new(move || {
                if let Some(session) = host.upgrade() {
                    session.tell(News::List);
                }
            }));
            AppSession {
                stores,
                list,
                logins: SavedLogins::new(stores),
                device,
                open: Mutex::default(),
                revocations: Mutex::default(),
                hear: OnceLock::new(),
                myself: myself.clone(),
            }
        })
    }

    /// Who hears of what changed. Once: the host lives as long as the app.
    pub fn listen(&self, hear: Hear) {
        let _ = self.hear.set(hear);
    }

    fn tell(&self, news: News) {
        if let Some(hear) = self.hear.get() {
            hear(news);
        }
    }

    fn open(&self) -> MutexGuard<'_, Open> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn known(&self) -> Known {
        let open = self.open();
        let client = open.client.as_ref();
        Known {
            is_unreachable: client.is_some_and(|c| c.reachability.reached() == Reached::No),
            server_version: client.and_then(|client| client.server_version.clone()),
        }
    }

    /// The app came on screen, or left it: only on screen it looks whether the server is there.
    pub fn set_on_screen(&self, is_on_screen: bool) {
        let reachability = {
            let mut open = self.open();
            if std::mem::replace(&mut open.is_on_screen, is_on_screen) == is_on_screen {
                return;
            }
            open.client.as_ref().map(|c| c.reachability.clone())
        };
        match reachability {
            Some(reachability) if is_on_screen => reachability.start(),
            Some(reachability) => reachability.stop(),
            None => {}
        }
    }

    /// Asks the server at once whether it is there.
    pub fn retry(&self) {
        let reachability = {
            let open = self.open();
            open.client.as_ref().map(|c| c.reachability.clone())
        };
        if let Some(reachability) = reachability {
            reachability.retry();
        }
    }

    /// The account that this client is signed in to, while it is the open one of the server the app works with.
    fn open_account_of(&self, sign_in: &Arc<SignIn>) -> Option<SavedAccount> {
        let (server, account) = {
            let open = self.open();
            let client = open.client.as_ref().filter(|c| c.is(sign_in))?;
            (client.server.clone(), client.account.clone()?)
        };
        let state = self.list.state();
        let is_its_server = active(&state).is_some_and(|active| active.url == server);
        let open = open_account(&state).filter(|open| is_its_server && open.id == account);
        open.cloned()
    }

    /// The open client's login; None: there is no client.
    fn sign_in(&self) -> Option<Arc<SignIn>> {
        self.open().client.as_ref().map(|c| c.sign_in.clone())
    }

    /// Nobody acts any more, and nobody is remembered to: Who's watching asks again.
    pub fn clear_profile(&self) -> Result<(), SessionError> {
        if let Some(account) = self.sign_in().and_then(|it| self.open_account_of(&it)) {
            self.logins.keep_proof(&account.credential_key, None)?;
        }
        self.forget_profile(None)
    }

    /// The open account doesn't remember this profile any more; None: whichever it is.
    pub fn forget_profile(&self, profile: Option<&str>) -> Result<(), SessionError> {
        let state = self.list.state();
        let Some(open) = open_account(&state) else {
            return Ok(());
        };
        if profile.is_some() && open.profile_id.as_deref() != profile {
            return Ok(());
        }
        self.list.update_account(&open.id, |account| {
            account.profile_id = None;
            account.profile_name = None;
            account.profile_avatar = None;
        })?;
        Ok(())
    }

    /// What the server calls the open account.
    pub fn learn_username(&self, name: Option<&str>) -> Result<(), SessionError> {
        let state = self.list.state();
        let Some(name) = name.filter(|name| !name.trim().is_empty()) else {
            return Ok(());
        };
        let is_news = |open: &&SavedAccount| open.username.as_deref() != Some(name);
        if let Some(open) = open_account(&state).filter(is_news) {
            (self.list).update_account(&open.id, |account| account.username = Some(name.into()))?;
        }
        Ok(())
    }

    /// How many profiles the client's account has, for the pages that show it without asking.
    pub fn record_profile_count(
        &self,
        sign_in: &Arc<SignIn>,
        count: i32,
    ) -> Result<(), SessionError> {
        if let Some(account) = self.open_account_of(sign_in) {
            self.list.record_profile_count(&account.id, count)?;
        }
        Ok(())
    }
}

/// Whether both are the same server's address.
fn is_active(state: &SavedServerState, server: &str) -> bool {
    active(state).is_some_and(|active| active.url == to_base_url(server))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
