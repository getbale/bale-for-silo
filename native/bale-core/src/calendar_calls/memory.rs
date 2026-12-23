//! What the reads for the cards' art found. It belongs to the session, so that a return to the Calendar shows its art at
//! once, and to one profile: a detail has the viewer's progress and depends on the libraries they may see.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::art::{Detail, Lookup};
use crate::api::{Api, ApiError, Stop};
use crate::http::unix_now;
use crate::page_calls::unless_ended;

const CAPACITY: usize = 256;
/// How often a call that waits for another one's read looks whether it was stopped itself.
const STOP_CHECK: Duration = Duration::from_millis(50);

#[derive(Default)]
pub struct ArtMemory(Mutex<State>);

#[derive(Default)]
struct State {
    profile: Option<String>,
    kept: HashMap<Lookup, Kept>,
    /// Counts up with every use of an entry.
    uses: u64,
    /// The reads under way.
    reads: HashMap<ReadKey, Arc<Read>>,
}

struct Kept {
    detail: Detail,
    last_use: u64,
}

/// A read, and the profile it is made for.
type ReadKey = (Option<String>, Lookup);

/// A read others may wait for.
#[derive(Default)]
struct Read {
    outcome: Mutex<Option<Outcome>>,
    done: Condvar,
}

#[derive(Clone)]
enum Outcome {
    Found(Detail),
    Failed,
    /// The call was stopped or its login refused, which says nothing about the detail.
    GivenUp,
}

impl ArtMemory {
    /// What is known without a read.
    pub fn known(&self, api: Api, lookup: &Lookup) -> Option<Detail> {
        self.state().known(&profile_of(api), lookup, now())
    }

    /// The detail, read unless it is known; None when it can't be read now. A detail that is being read isn't asked for
    /// again: this waits for the answer.
    pub fn read(&self, api: Api, lookup: &Lookup) -> Result<Option<Detail>, ApiError> {
        let key = (profile_of(api), lookup.clone());
        loop {
            let other = {
                let mut state = self.state();
                if let Some(detail) = state.known(&key.0, lookup, now()) {
                    return Ok(Some(detail));
                }
                let other = state.reads.get(&key).cloned();
                if other.is_none() {
                    state.reads.insert(key.clone(), Arc::default());
                }
                other
            };
            let Some(other) = other else {
                return self.ask(api, key);
            };
            match other.wait(api.stop)? {
                Outcome::Found(detail) => return Ok(Some(detail)),
                Outcome::Failed => return Ok(None),
                Outcome::GivenUp => {}
            }
        }
    }

    fn ask(&self, api: Api, key: ReadKey) -> Result<Option<Detail>, ApiError> {
        let lookup = key.1.clone();
        let mut asked = Asked {
            memory: self,
            key,
            outcome: Outcome::GivenUp,
        };
        let detail = unless_ended(lookup.ask(api))?;
        asked.outcome = detail.clone().map_or(Outcome::Failed, Outcome::Found);
        Ok(detail)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A read this call makes. However it ends, those who wait for it learn it.
struct Asked<'a> {
    memory: &'a ArtMemory,
    key: ReadKey,
    outcome: Outcome,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        let mut state = self.memory.state();
        let read = state.reads.remove(&self.key);
        if let Outcome::Found(detail) = &self.outcome {
            state.keep(&self.key, detail.clone());
        }
        drop(state);
        if let Some(read) = read {
            let mut outcome = read.outcome.lock().unwrap_or_else(PoisonError::into_inner);
            *outcome = Some(self.outcome.clone());
            read.done.notify_all();
        }
    }
}

impl Read {
    fn wait(&self, stop: &Stop) -> Result<Outcome, ApiError> {
        let mut outcome = self.outcome.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(outcome) = &*outcome {
                return Ok(outcome.clone());
            }
            if stop.is_stopped() {
                return Err(ApiError::Stopped);
            }
            let waited = self.done.wait_timeout(outcome, STOP_CHECK);
            outcome = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl State {
    /// A detail with an address that has run out counts as none.
    fn known(&mut self, profile: &Option<String>, lookup: &Lookup, now: i64) -> Option<Detail> {
        if self.profile != *profile {
            self.profile.clone_from(profile);
            self.kept.clear();
        }
        if self.kept.get(lookup)?.detail.has_expired(now) {
            self.kept.remove(lookup);
            return None;
        }
        let kept = self.kept.get_mut(lookup)?;
        self.uses += 1;
        kept.last_use = self.uses;
        Some(kept.detail.clone())
    }

    /// Unless the memory is another profile's by now.
    fn keep(&mut self, (profile, lookup): &ReadKey, detail: Detail) {
        if self.profile != *profile {
            return;
        }
        if self.kept.len() == CAPACITY && !self.kept.contains_key(lookup) {
            let oldest = self.kept.iter().min_by_key(|(_, kept)| kept.last_use);
            if let Some(oldest) = oldest.map(|(lookup, _)| lookup.clone()) {
                self.kept.remove(&oldest);
            }
        }
        self.uses += 1;
        let last_use = self.uses;
        self.kept.insert(lookup.clone(), Kept { detail, last_use });
    }
}

fn profile_of(api: Api) -> Option<String> {
    let mut headers = api.headers.iter();
    let profile = headers.find(|(name, _)| name.eq_ignore_ascii_case("X-Profile-Id"));
    profile.map(|(_, id)| id.clone())
}

fn now() -> i64 {
    unix_now() as i64
}

#[cfg(test)]
mod tests;
