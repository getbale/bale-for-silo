//! The questions a viewer's player has open. Each has a number, is answered once and can be called off meanwhile.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;

use super::error::SessionError;
use crate::api::Stop;

/// The JSON of an answer.
pub type Answer = Result<Vec<u8>, SessionError>;

pub struct Asks {
    /// Hears every answer, from whichever thread has it.
    hear: Box<dyn Fn(u64, Answer) + Send + Sync>,
    open: Mutex<HashMap<u64, Arc<Stop>>>,
}

impl Asks {
    pub fn new(hear: impl Fn(u64, Answer) + Send + Sync + 'static) -> Self {
        Asks {
            hear: Box::new(hear),
            open: Mutex::default(),
        }
    }

    fn open(&self) -> MutexGuard<'_, HashMap<u64, Arc<Stop>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin(&self, number: u64) -> Arc<Stop> {
        let stop = Arc::new(Stop::default());
        self.open().insert(number, stop.clone());
        stop
    }

    /// Nobody waits for this answer anymore.
    pub fn call_off(&self, number: u64) {
        if let Some(stop) = self.open().get(&number) {
            stop.stop();
        }
    }

    pub fn call_off_all(&self) {
        self.open().values().for_each(|stop| stop.stop());
    }

    pub fn answer(&self, number: u64, answer: Answer) {
        self.open().remove(&number);
        (self.hear)(number, answer);
    }
}

pub fn json(value: &impl Serialize) -> Answer {
    serde_json::to_vec(value).map_err(|_| SessionError::Broken("an answer is not JSON"))
}
