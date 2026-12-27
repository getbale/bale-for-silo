//! The secrets of the saved accounts, as several threads change them: a page that opens a profile, a login that was renewed,
//! and somebody who signs out.
//!
//! The vault is slow and the UI thread changes logins too, so it is never asked while a lock is held. Whoever comes last says
//! what will be stored: a thread that finds another one writing for the same account leaves its secrets to that one.

use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::app_storage::{StoreError, Stores, sign_ins};

/// No `Debug`: it is made of credentials.
#[derive(Clone, PartialEq)]
pub struct Secrets {
    pub refresh_token: String,
    pub access_token: Option<String>,
    pub proof: Proof,
}

/// That the PIN of the account's profile was given.
#[derive(Clone, PartialEq)]
pub enum Proof {
    /// The stored one still counts.
    AsBefore,
    Is(Option<String>),
}

enum Change {
    Keep(Secrets),
    Proof(Option<String>),
    Forget,
}

#[derive(Default)]
struct Slot {
    /// Counts the changes of this account's secrets.
    version: u64,
    /// What isn't in the vault yet, in the order it was asked for.
    waiting: Vec<Change>,
    is_writing: bool,
}

pub struct SavedLogins {
    stores: &'static Stores,
    slots: Mutex<HashMap<String, Slot>>,
    written: Condvar,
}

impl SavedLogins {
    pub fn new(stores: &'static Stores) -> Self {
        SavedLogins {
            stores,
            slots: Mutex::default(),
            written: Condvar::new(),
        }
    }

    fn slots(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the account can be opened without signing in again.
    pub fn has_session(&self, key: &str) -> bool {
        self.settle(key);
        sign_ins::has_session(self.stores, key)
    }

    pub fn refresh_token(&self, key: &str) -> Option<String> {
        self.settle(key);
        sign_ins::refresh_token(self.stores, key)
    }

    pub fn access_token(&self, key: &str) -> Option<String> {
        self.settle(key);
        sign_ins::access_token(self.stores, key)
    }

    pub fn profile_proof(&self, key: &str) -> Option<String> {
        self.settle(key);
        sign_ins::profile_proof(self.stores, key)
    }

    /// Waits for what another thread is writing for this account just now.
    fn settle(&self, key: &str) {
        let mut slots = self.slots();
        while slots.get(key).is_some_and(|slot| slot.is_writing) {
            slots = (self.written.wait(slots)).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// `secrets` runs when it is this thread's turn to say what is stored, so that the newest login is stored last.
    pub fn keep(&self, key: &str, secrets: impl FnOnce() -> Secrets) -> Result<(), StoreError> {
        self.ask(key, || Change::Keep(secrets()), None).1
    }

    pub fn keep_proof(&self, key: &str, proof: Option<String>) -> Result<(), StoreError> {
        self.ask(key, || Change::Proof(proof), None).1
    }

    /// The account left this device, or the server refused its login.
    pub fn forget(&self, key: &str) {
        // Forgetting never fails.
        let _ = self.ask(key, || Change::Forget, None);
    }

    /// Keeps these secrets while `may_keep` agrees, and answers whether they were kept. It is asked without a lock, and again
    /// when the account's secrets changed meanwhile, so what it saw still holds when they are kept. Returns once they are
    /// in the vault.
    pub fn keep_if(
        &self,
        key: &str,
        secrets: impl Fn() -> Secrets,
        may_keep: impl Fn() -> bool,
    ) -> Result<bool, StoreError> {
        loop {
            let seen = self.slots().get(key).map_or(0, |slot| slot.version);
            if !may_keep() {
                return Ok(false);
            }
            match self.ask(key, || Change::Keep(secrets()), Some(seen)) {
                (true, stored) => {
                    self.settle(key);
                    return stored.map(|()| true);
                }
                (false, _) => continue,
            }
        }
    }

    /// Writes the change, unless the secrets changed since `seen`. The first answer says whether it was taken.
    fn ask(
        &self,
        key: &str,
        change: impl FnOnce() -> Change,
        seen: Option<u64>,
    ) -> (bool, Result<(), StoreError>) {
        {
            let mut slots = self.slots();
            let slot = slots.entry(key.to_owned()).or_default();
            if seen.is_some_and(|seen| seen != slot.version) {
                return (false, Ok(()));
            }
            slot.version += 1;
            slot.waiting.push(change());
            if slot.is_writing {
                return (true, Ok(()));
            }
            slot.is_writing = true;
        }
        (true, self.write_waiting(key))
    }

    /// Until nobody asked for more meanwhile. The last answer counts: it is the one of what is stored now.
    fn write_waiting(&self, key: &str) -> Result<(), StoreError> {
        let mut stored = Ok(());
        loop {
            let waiting = {
                let mut slots = self.slots();
                let slot = slots.entry(key.to_owned()).or_default();
                if slot.waiting.is_empty() {
                    slot.is_writing = false;
                    self.written.notify_all();
                    return stored;
                }
                std::mem::take(&mut slot.waiting)
            };
            for change in waiting {
                stored = self.write(key, change);
            }
        }
    }

    fn write(&self, key: &str, change: Change) -> Result<(), StoreError> {
        let secrets = match change {
            Change::Keep(secrets) => secrets,
            Change::Proof(proof) => {
                return sign_ins::keep_profile_proof(self.stores, key, proof.as_deref());
            }
            Change::Forget => {
                sign_ins::forget(self.stores, key);
                return Ok(());
            }
        };
        sign_ins::keep_refresh_token(self.stores, key, &secrets.refresh_token)?;
        sign_ins::keep_access_token(self.stores, key, secrets.access_token.as_deref())?;
        match secrets.proof {
            Proof::AsBefore => Ok(()),
            Proof::Is(proof) => sign_ins::keep_profile_proof(self.stores, key, proof.as_deref()),
        }
    }
}

#[cfg(test)]
mod tests;
