//! The login of one signed-in client: its tokens, whose account it is, and the profile that acts. Every request asks it for
//! the headers of the moment, and nothing else leaves it: tokens and proofs are in no log and no error.
//!
//! A login is renewed ahead of its end and after the server refused it (sign_in/renewal.rs). When the server refuses to renew
//! it as well, the session is over (sign_in/ended.rs).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::account_calls::session::{self, Account, RefreshArguments, Tokens};
use crate::api::{Api, ApiError, Stop};
use crate::session_memory::Memory;

mod asking;
mod ended;
mod headers;
pub mod in_a_file;
mod renewal;
mod switched;
#[cfg(test)]
pub(crate) mod tests;
mod viewer;

pub use asking::{Asking, MayRefuseLogin, Renewal, Unanswered};
use ended::Ending;
pub use headers::{Headers, is_without_login, token};
pub use renewal::NoLogin;
use renewal::Turn;
use switched::ClosedProfile;
pub(crate) use switched::may_be_opened;
pub use viewer::{ActingAs, Viewer};

/// The end of the time that .NET can tell, in Unix milliseconds: C# reads these times.
const LAST_MOMENT: i64 = 253_402_300_799_999;

/// What the server answers to a renewal of this refresh token; None: with nothing.
type Renew = dyn Fn(&str) -> Result<Option<Tokens>, ApiError> + Send + Sync;

pub struct SignIn {
    /// What every request says of this app and this device, with or without a login.
    device: Headers,
    renew: Box<Renew>,
    memory: Arc<Memory>,
    /// Never held while a store, the server or C# is asked: the UI thread waits for it.
    state: Mutex<State>,
    turn: Arc<Turn>,
    owner: Mutex<Option<Arc<dyn Owner>>>,
    /// The time that a test set, in Unix milliseconds; 0: none did.
    #[cfg(any(test, feature = "debug-probes"))]
    pub set_time: std::sync::atomic::AtomicI64,
}

/// Whoever keeps the login between two starts of the app, and shows the way to a new one.
pub trait Owner: Send + Sync {
    /// The server renewed a login. No call goes on with it before this returns.
    fn renewed(&self, renewed: &Renewed);

    /// The server refuses to renew the login, which is forgotten already. No waiting call fails before this returns, so that
    /// the sign-in page is open before a page can show an error of its own.
    fn ended(&self);
}

/// A login that was renewed. No `Debug`: it is made of credentials.
pub struct Renewed {
    /// The saved account that it belongs to, by its `credential_key`. It may not be the open one any more.
    pub kept_as: Option<String>,
    /// The refresh token that was sent. The server may not take it again.
    pub sent: String,
    pub refresh_token: String,
    pub access_token: String,
    /// In Unix milliseconds; None: the server didn't say.
    pub expires_at: Option<i64>,
    /// The requests go on with it. False: another account was opened meanwhile, or nobody is signed in any more.
    pub is_in_use: bool,
}

#[derive(Default)]
struct State {
    access_token: Option<String>,
    refresh_token: Option<String>,
    /// In Unix milliseconds; None: nobody said.
    expires_at: Option<i64>,
    account: Option<Account>,
    /// The saved account whose login this is, by its `credential_key`; None: it isn't saved, or not yet.
    kept_as: Option<String>,
    profile: Option<String>,
    /// That the profile's PIN was given.
    proof: Option<String>,
    /// Count the accounts and the selected profiles, so that an answer can be told from one for somebody else.
    account_number: u64,
    selection: u64,
    /// The profile that Who's watching can go back to.
    closed: Option<ClosedProfile>,
    /// Since the server ended the session, until the next sign-in.
    ending: Option<Arc<Ending>>,
    /// Counts what [`Known`] shows.
    version: u64,
}

impl State {
    fn is_signed_in(&self) -> bool {
        self.access_token.is_some() || self.refresh_token.is_some()
    }

    /// Whether the tokens end soon, or there is nothing to send yet.
    fn is_due(&self, now: i64) -> bool {
        self.refresh_token.is_some()
            && (self.access_token.is_none()
                || (self.expires_at).is_some_and(|end| now >= end - renewal::MARGIN))
    }

    /// Everybody is signed out. What tells one account from the next stays.
    fn forget(&mut self) {
        *self = State {
            account_number: self.account_number + 1,
            selection: self.selection,
            ending: self.ending.take(),
            version: self.version,
            ..State::default()
        };
    }
}

/// A saved login, as it comes back at the start.
#[derive(Default, Deserialize)]
pub struct Saved {
    pub refresh_token: String,
    #[serde(default)]
    pub access_token: Option<String>,
    /// In Unix milliseconds. Without it the login is renewed before its first use.
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub proof: Option<String>,
    #[serde(default)]
    pub kept_as: Option<String>,
}

/// A login that the server has just given to somebody who signed in.
#[derive(Default, Deserialize)]
pub struct Fresh {
    pub tokens: Tokens,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub proof: Option<String>,
}

/// What everybody may know of a login.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Known {
    pub version: u64,
    pub is_signed_in: bool,
    pub account: Option<Account>,
    pub profile: Option<String>,
    /// In Unix milliseconds.
    pub expires_at: Option<i64>,
    pub viewer: Viewer,
}

impl SignIn {
    /// `server`: its address without a slash at its end. `device`: the headers of [`SignIn::device`].
    pub fn new(server: String, device: Headers, memory: Arc<Memory>) -> Arc<Self> {
        let sent = device.clone();
        let renew = move |refresh_token: &str| {
            let api = Api {
                server: &server,
                headers: &sent,
                // Nobody ends it: the server may have renewed the login by then, and its answer would be lost.
                stop: &Stop::default(),
            };
            let refresh_token = refresh_token.to_owned();
            session::refresh(api, &RefreshArguments { refresh_token })
        };
        Self::with_renewal(device, memory, Box::new(renew))
    }

    fn with_renewal(device: Headers, memory: Arc<Memory>, renew: Box<Renew>) -> Arc<Self> {
        Arc::new(SignIn {
            device,
            renew,
            memory,
            state: Mutex::default(),
            turn: Arc::default(),
            owner: Mutex::default(),
            #[cfg(any(test, feature = "debug-probes"))]
            set_time: Default::default(),
        })
    }

    /// The time in Unix milliseconds.
    fn now(&self) -> i64 {
        #[cfg(any(test, feature = "debug-probes"))]
        if let set @ 1.. = self.set_time.load(std::sync::atomic::Ordering::Relaxed) {
            return set;
        }
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        since.map_or(0, |since| since.as_millis().try_into().unwrap_or(i64::MAX))
    }

    /// When tokens end that last for so many seconds from now.
    fn end_of(&self, expires_in: Option<i64>) -> Option<i64> {
        let lasts = expires_in.filter(|seconds| *seconds > 0)?;
        let end = self.now().saturating_add(lasts.saturating_mul(1000));
        Some(end.min(LAST_MOMENT))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes what [`Known`] shows.
    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state();
        state.version += 1;
        change(&mut state)
    }

    pub fn device(&self) -> &Headers {
        &self.device
    }

    pub fn belongs_to(&self, owner: Arc<dyn Owner>) {
        *self.owner.lock().unwrap_or_else(PoisonError::into_inner) = Some(owner);
    }

    pub(crate) fn owner(&self) -> Option<Arc<dyn Owner>> {
        (self.owner.lock().unwrap_or_else(PoisonError::into_inner)).clone()
    }

    pub fn known(&self) -> Known {
        let state = self.state();
        Known {
            version: state.version,
            is_signed_in: state.is_signed_in(),
            account: state.account.clone(),
            profile: state.profile.clone(),
            expires_at: state.expires_at,
            viewer: state.viewer(),
        }
    }

    /// Changes with every change of [`Self::known`].
    pub fn version(&self) -> u64 {
        self.state().version
    }

    /// Opens a saved login without asking the server: the first request renews it when it has to.
    pub fn restore(&self, saved: Saved) {
        self.forget_viewer();
        let now = self.now();
        self.change(|state| {
            state.forget();
            state.ending = None;
            state.refresh_token = Some(saved.refresh_token);
            state.access_token = saved.access_token;
            state.expires_at = Some(saved.expires_at.unwrap_or(now));
            state.kept_as = saved.kept_as;
            state.proof = saved.proof.filter(|_| saved.profile.is_some());
            state.profile = saved.profile;
        });
    }

    pub fn sign_in(&self, fresh: Fresh) {
        self.forget_viewer();
        let expires_at = self.end_of(fresh.tokens.expires_in);
        self.change(|state| {
            state.forget();
            state.ending = None;
            state.access_token = fresh.tokens.access_token;
            state.refresh_token = fresh.tokens.refresh_token;
            state.expires_at = expires_at;
            state.account = fresh.tokens.user;
            state.profile = fresh.profile;
            state.proof = fresh.proof;
        });
    }

    /// The saved account that this login belongs to from now on, by its `credential_key`.
    pub fn is_kept_as(&self, key: String) {
        self.state().kept_as = Some(key);
    }

    /// Forgets the login on this device only. The server hears nothing of it.
    pub fn forget(&self) {
        self.forget_viewer();
        self.change(State::forget);
    }

    /// What the last account or profile knew is not the next one's.
    fn forget_viewer(&self) {
        self.memory.household.forget();
        self.memory.settings.forget();
    }

    /// Who the account belongs to, as the server just said. Not when somebody else has signed in since `asked`.
    pub fn learn_account(&self, asked: Viewer, account: Option<Account>) {
        self.change(|state| {
            if state.account_number == asked.account {
                state.account = account;
            }
        });
    }

    /// The login of the moment, for whoever saves it; None: there is no refresh token. The caller must not show it to anybody.
    pub(crate) fn kept(&self) -> Option<Kept> {
        let state = self.state();
        Some(Kept {
            refresh_token: state.refresh_token.clone()?,
            access_token: state.access_token.clone(),
            proof: state.proof.clone(),
            #[cfg(any(test, feature = "debug-probes"))]
            kept_as: state.kept_as.clone(),
        })
    }
}

/// What is saved of a login. No `Debug`: it is made of credentials.
#[cfg_attr(feature = "debug-probes", derive(Serialize))]
pub(crate) struct Kept {
    pub refresh_token: String,
    pub access_token: Option<String>,
    pub proof: Option<String>,
    /// For the tests: whoever saves a login says itself whose it is.
    #[cfg(any(test, feature = "debug-probes"))]
    pub kept_as: Option<String>,
}
