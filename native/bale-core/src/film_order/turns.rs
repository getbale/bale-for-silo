//! Films give their memory back one after another, in the order in which their closes were asked for: a new film opens
//! only once the decoders before it are gone.

use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

#[derive(Default)]
struct Queue {
    last: u64,
    waiting: BTreeSet<u64>,
}

#[derive(Default)]
pub struct Turns {
    queue: Mutex<Queue>,
    changed: Condvar,
}

/// A place in the queue. Dropped, it lets the next one go on.
pub struct Turn {
    turns: Arc<Turns>,
    number: u64,
}

impl Turns {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Never waits.
    pub fn take(self: &Arc<Self>) -> Turn {
        let mut queue = self.queue();
        queue.last += 1;
        let number = queue.last;
        queue.waiting.insert(number);
        drop(queue);
        Turn {
            turns: self.clone(),
            number,
        }
    }
}

impl Turn {
    /// Waits for every turn that was taken before this one.
    pub fn wait(&self) {
        let mut queue = self.turns.queue();
        while queue
            .waiting
            .first()
            .is_some_and(|&first| first < self.number)
        {
            let waited = self.turns.changed.wait(queue);
            queue = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.turns.queue().waiting.remove(&self.number);
        self.turns.changed.notify_all();
    }
}
