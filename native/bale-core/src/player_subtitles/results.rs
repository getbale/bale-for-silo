//! What workers have done, on its way to the UI thread. A worker only puts it here and says so; the player then asks for
//! the next step on the UI thread, where everything changes.

use std::sync::{Arc, Mutex, PoisonError};

use super::play::FetchError;
use crate::subtitle_stage::{FetchOutcome, StagedSubtitle};

pub struct Done<W> {
    /// The job's.
    pub number: u64,
    pub outcome: Outcome<W>,
}

pub enum Outcome<W> {
    Text(Result<FetchOutcome, FetchError>),
    /// The layer's result for a text that it loaded.
    Loaded(i32),
    Window(Result<StagedSubtitle, FetchError>),
    /// None: it could not be decoded.
    Decoded(Option<W>),
    /// The job panicked, or never began.
    Broken,
}

pub struct Results<W> {
    done: Mutex<Vec<Done<W>>>,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl<W> Results<W> {
    /// `wake` is called from a worker after every job.
    pub fn new(wake: Box<dyn Fn() + Send + Sync>) -> Self {
        Results {
            done: Mutex::default(),
            wake,
        }
    }

    pub fn take(&self) -> Vec<Done<W>> {
        std::mem::take(&mut *self.done.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The one result that a job owes. A job that ends without giving it is broken, so nothing waits for it forever.
pub struct Owed<W> {
    pub results: Arc<Results<W>>,
    pub number: u64,
    pub outcome: Outcome<W>,
}

impl<W> Owed<W> {
    pub fn give(mut self, outcome: Outcome<W>) {
        self.outcome = outcome;
    }
}

impl<W> Drop for Owed<W> {
    fn drop(&mut self) {
        let done = Done {
            number: self.number,
            outcome: std::mem::replace(&mut self.outcome, Outcome::Broken),
        };
        let mut results = (self.results.done.lock()).unwrap_or_else(PoisonError::into_inner);
        results.push(done);
        drop(results);
        (self.results.wake)();
    }
}
