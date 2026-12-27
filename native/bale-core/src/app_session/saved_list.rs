//! The saved servers and accounts, as the app works with them: one file, and what it holds. The rules of every change are
//! in saved_servers.rs.
//!
//! A change counts once it is written: a failed write leaves the list as it was, here and in the file. Reading the list never
//! waits for a write.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::app_storage::device::new_plain_id;
use crate::saved_servers::{
    self as rules, AccountRoute, RemoveResult, SavedAccount, SavedServer, SavedServerState,
};

mod file;
mod first_read;

pub use file::{InFile, InMemory, Place};
pub use first_read::Before;

/// Why the list can't be had, or stayed as it was. No text of it says what the list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    /// What is stored is no list, or can't be opened. It is never taken for an empty one, nor written over.
    Unreadable,
    /// The change isn't possible: a rule of saved_servers.rs says why.
    Refused(&'static str),
    NotWritten,
}

impl std::fmt::Display for ListError {
    fn fmt(&self, text: &mut std::fmt::Formatter) -> std::fmt::Result {
        text.write_str(match self {
            Self::Unreadable => "Saved server list is unreadable.",
            Self::Refused(why) => why,
            Self::NotWritten => "The saved server list could not be written.",
        })
    }
}

/// The time in Unix milliseconds.
type Clock = Box<dyn Fn() -> i64 + Send + Sync>;

/// Runs on the thread that changed the list, before anybody else can change it. It only passes it on.
type Changed = Box<dyn Fn() + Send + Sync>;

pub struct SavedList {
    place: Box<dyn Place>,
    clock: Clock,
    /// Held while a change is written, so that no other one is lost. Nobody who only reads waits for it.
    changing: Mutex<()>,
    state: Mutex<Arc<SavedServerState>>,
    version: AtomicU64,
    changed: OnceLock<Changed>,
}

fn system_time() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis().try_into().unwrap_or(i64::MAX))
}

impl SavedList {
    /// Reads the list. On the first start with accounts it is made from what older versions kept (`before`), and written at
    /// once: from then on the file says that this was done, also when the last server is removed.
    pub fn open(place: Box<dyn Place>, before: &dyn Before) -> Result<Self, ListError> {
        Self::open_at(place, before, Box::new(system_time))
    }

    /// A made-up list, which nothing came before.
    #[cfg(any(test, feature = "debug-probes"))]
    pub(super) fn empty(place: Box<dyn Place>) -> Result<Self, ListError> {
        Self::open(place, &first_read::Nothing)
    }

    pub(super) fn open_at(
        place: Box<dyn Place>,
        before: &dyn Before,
        clock: Clock,
    ) -> Result<Self, ListError> {
        let state = match place.read().map_err(|_| ListError::Unreadable)? {
            Some(text) => file::read(&text)?,
            None => {
                let state = first_read::from_older_versions(before, clock())?;
                write(&*place, &state)?;
                state
            }
        };
        Ok(SavedList {
            place,
            clock,
            changing: Mutex::default(),
            state: Mutex::new(Arc::new(state)),
            version: AtomicU64::new(1),
            changed: OnceLock::new(),
        })
    }

    /// Who hears of every change. Once.
    pub(super) fn on_change(&self, changed: Changed) {
        let _ = self.changed.set(changed);
    }

    /// The list of the moment. It doesn't change any more.
    pub fn state(&self) -> Arc<SavedServerState> {
        lock(&self.state).clone()
    }

    /// Changes with every change of the list.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// Writes what `change` makes of the list, and only then lets everybody see it. None: there is nothing to change.
    fn change<T>(
        &self,
        change: impl FnOnce(&SavedServerState) -> Result<Option<(SavedServerState, T)>, ListError>,
    ) -> Result<Option<T>, ListError> {
        let _only_one = lock(&self.changing);
        let Some((next, answer)) = change(&self.state())? else {
            return Ok(None);
        };
        write(&*self.place, &next)?;
        *lock(&self.state) = Arc::new(next);
        self.version.fetch_add(1, Ordering::AcqRel);
        if let Some(changed) = self.changed.get() {
            changed();
        }
        Ok(Some(answer))
    }

    /// For a change that always writes, also when it changes nothing.
    fn put(
        &self,
        change: impl FnOnce(SavedServerState) -> Result<SavedServerState, &'static str>,
    ) -> Result<(), ListError> {
        let changed = self.change(|state| {
            let next = change(state.clone()).map_err(ListError::Refused)?;
            Ok(Some((next, ())))
        });
        changed.map(drop)
    }

    fn take(
        &self,
        change: impl FnOnce(SavedServerState) -> Result<RemoveResult, &'static str>,
    ) -> Result<Vec<SavedAccount>, ListError> {
        let removed = self.change(|state| {
            let RemoveResult { state, removed } =
                change(state.clone()).map_err(ListError::Refused)?;
            Ok(Some((state, removed)))
        });
        Ok(removed?.unwrap_or_default())
    }

    /// Saves the server when it is new, and makes it the active one with the account on it that was used last and still has a
    /// session; without one nobody is open, and somebody signs in.
    pub fn add_and_activate(
        &self,
        server: &str,
        name: Option<String>,
        verified_id: Option<String>,
    ) -> Result<(), ListError> {
        let now = (self.clock)();
        self.put(|state| {
            Ok(rules::add_and_activate(
                state,
                server,
                name,
                verified_id,
                now,
            ))
        })
    }

    /// Opens an account of a saved server; None opens the server with nobody, where somebody new signs in.
    pub fn activate_account(
        &self,
        server_id: &str,
        account_id: Option<String>,
    ) -> Result<(), ListError> {
        let now = (self.clock)();
        self.put(|state| rules::activate_account(state, server_id, account_id, now))
    }

    /// The server's own name for itself, when it is the active one.
    pub fn learn_name(&self, server: &str, name: &str) -> Result<(), ListError> {
        let changed = self.change(|state| {
            let Some(active) = active(state).filter(|active| active.url == server) else {
                return Ok(None);
            };
            let named = SavedServer {
                fetched_name: Some(name.to_owned()),
                ..active.clone()
            };
            Ok(Some((rules::update_active(state.clone(), named), ())))
        });
        changed.map(drop)
    }

    /// Changes one account, open or not. False when it isn't saved any more. Whose it is and where its secrets lie never
    /// changes.
    pub fn update_account(
        &self,
        id: &str,
        update: impl FnOnce(&mut SavedAccount),
    ) -> Result<bool, ListError> {
        let changed = self.change(|state| {
            let Some(mut account) = state.accounts.iter().find(|a| a.id == id).cloned() else {
                return Ok(None);
            };
            update(&mut account);
            Ok(rules::update_account(state.clone(), id, account).map(|next| (next, ())))
        });
        Ok(changed?.is_some())
    }

    /// How many profiles the account has. True when that is news; otherwise nothing is written.
    pub fn record_profile_count(&self, id: &str, count: i32) -> Result<bool, ListError> {
        let changed = self.change(|state| {
            Ok(rules::record_profile_count(state.clone(), id, count).map(|next| (next, ())))
        });
        Ok(changed?.is_some())
    }

    /// Somebody signed in on the active server: the account that is open now. One that is saved there already is refreshed.
    pub fn adopt_sign_in(
        &self,
        server_user_id: Option<String>,
        username: Option<String>,
    ) -> Result<SavedAccount, ListError> {
        let now = (self.clock)();
        let adopted = self.change(|state| {
            let adopted =
                rules::adopt_sign_in(state.clone(), server_user_id, username, now, new_plain_id());
            let adopted = adopted.map_err(ListError::Refused)?;
            Ok(Some((adopted.state, adopted.account)))
        });
        adopted?.ok_or(ListError::Refused("Nobody signed in."))
    }

    /// The server refused the account's login. It stays saved.
    pub fn mark_needs_sign_in(&self, id: &str) -> Result<(), ListError> {
        self.put(|state| Ok(rules::mark_needs_sign_in(state, id)))
    }

    /// Takes the account off this device, and its server with every other account when `removes_server`. Answers who is
    /// gone: their secrets are to be forgotten now, and not before.
    pub fn remove_account(
        &self,
        id: &str,
        removes_server: bool,
    ) -> Result<Vec<SavedAccount>, ListError> {
        self.take(|state| rules::remove_account(state, id, removes_server))
    }

    /// Forgets a server with every account on it, and answers them as [`Self::remove_account`] does.
    pub fn remove_server(&self, id: &str) -> Result<Vec<SavedAccount>, ListError> {
        self.take(|state| Ok(rules::remove_server(state, id)))
    }

    /// Servers that nobody has an account on any more, but for the active one, which somebody may be signing in to. Answers
    /// how many went.
    pub fn remove_accountless_servers(&self) -> Result<i32, ListError> {
        let removed = self.change(|state| {
            let next = rules::remove_accountless_servers(state.clone());
            Ok((next.removed_count > 0).then_some((next.state, next.removed_count)))
        });
        Ok(removed?.unwrap_or(0))
    }

    /// The viewer agreed to use this server without encryption.
    pub fn approve_http(&self, server: &str) -> Result<(), ListError> {
        let server = rules::to_base_url(server);
        if !server.starts_with("http://") {
            return Err(ListError::Refused(
                "Cleartext approval requires a valid HTTP origin.",
            ));
        }
        self.put(|state| Ok(rules::approve_http(state, &server)))
    }

    /// Nothing may be sent to this address before the viewer agreed to do without encryption.
    pub fn requires_http_approval(&self, server: &str) -> bool {
        rules::requires_http_approval(&self.state(), &rules::to_base_url(server))
    }

    /// The page that the app opens on. `has_session`: whether the account's login is still stored.
    pub fn route(
        &self,
        selection_required: bool,
        has_session: impl Fn(&SavedAccount) -> bool,
    ) -> AccountRoute {
        let state = self.state();
        let with_session = state.accounts.iter().filter(|a| !a.needs_sign_in);
        let ids: Vec<String> = with_session
            .filter(|account| has_session(account))
            .map(|account| account.id.clone())
            .collect();
        rules::route(&state, selection_required, &ids)
    }
}

/// The server that the app works with.
pub fn active(state: &SavedServerState) -> Option<&SavedServer> {
    let id = state.active_server_id.as_deref()?;
    state.entries.iter().find(|server| server.id == id)
}

/// The account that is open on it; None while somebody signs in there.
pub fn open_account(state: &SavedServerState) -> Option<&SavedAccount> {
    let id = state.active_account_id.as_deref()?;
    state.accounts.iter().find(|account| account.id == id)
}

fn write(place: &dyn Place, state: &SavedServerState) -> Result<(), ListError> {
    let text = file::text(state).ok_or(ListError::NotWritten)?;
    place.write(&text).map_err(|_| ListError::NotWritten)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
