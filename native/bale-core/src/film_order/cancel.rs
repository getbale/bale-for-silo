//! The end of a film that is still opening, from any thread: Back, a suspend, the start budget or a new mount.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::thread;

use super::Failure;

type Hook = Box<dyn FnOnce() + Send>;

/// Stays cancelled once it is.
#[derive(Default)]
pub struct Cancel {
    /// bale_gpu looks at this number while its engine waits for the source; anything but 0 ends that wait.
    flag: AtomicI32,
    hooks: Mutex<Vec<Hook>>,
}

impl Cancel {
    /// Returns once everything that waits for the film's bytes was told to give up. Never waits for the film itself.
    pub fn cancel(&self) {
        self.flag.store(1, Ordering::Release);
        let hooks = std::mem::take(&mut *self.hooks.lock().unwrap_or_else(PoisonError::into_inner));
        for hook in hooks {
            // One that panics must not keep the others from ending their waits.
            let _ = catch_unwind(AssertUnwindSafe(hook));
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire) != 0
    }

    pub fn flag(&self) -> &AtomicI32 {
        &self.flag
    }

    /// Runs `hook` when the film is cancelled, at once if it was already.
    pub fn when_cancelled(&self, hook: impl FnOnce() + Send + 'static) {
        {
            let mut hooks = self.hooks.lock().unwrap_or_else(PoisonError::into_inner);
            // Under the lock: `cancel` takes the hooks only after it has set the flag.
            if !self.is_cancelled() {
                hooks.push(Box::new(hook));
                return;
            }
        }
        hook();
    }

    /// Does `work`, which can't be interrupted, on a thread of its own, and stops waiting for it once the film is
    /// cancelled. What it makes after that is dropped, so a late reader is closed and never leaks.
    pub fn aside<T: Send + 'static>(
        &self,
        thread_name: &str,
        work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
    ) -> Result<T, Failure> {
        let (sends, answer) = channel();
        let gives_up = sends.clone();
        self.when_cancelled(move || {
            let _ = gives_up.send(Err(Failure::Cancelled));
        });
        let run = move || {
            let done = catch_unwind(AssertUnwindSafe(work));
            let _ = sends.send(done.unwrap_or(Err(Failure::Panicked)));
        };
        thread::Builder::new()
            .name(thread_name.to_owned())
            .spawn(run)
            .map_err(|_| Failure::OUT_OF_THREADS)?;
        answer.recv().unwrap_or(Err(Failure::Panicked))
    }
}
