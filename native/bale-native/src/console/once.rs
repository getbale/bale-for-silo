//! An answer that takes time, and is the same until the app ends.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

pub struct Once<T> {
    is_begun: AtomicBool,
    answer: OnceLock<T>,
}

impl<T> Default for Once<T> {
    fn default() -> Self {
        Self {
            is_begun: AtomicBool::new(false),
            answer: OnceLock::new(),
        }
    }
}

impl<T: Send + Sync> Once<T> {
    /// Finds it on a thread of its own, the first time. `failed` answers for a `find` that didn't come to an end.
    pub fn begin(
        &'static self,
        find: impl FnOnce() -> T + Send + 'static,
        failed: impl Fn() -> T + Copy + Send + 'static,
    ) {
        if self.is_begun.swap(true, Ordering::AcqRel) {
            return;
        }
        let run = move || {
            let found = catch_unwind(AssertUnwindSafe(find)).unwrap_or_else(|_| failed());
            _ = self.answer.set(found);
        };
        let thread = thread::Builder::new().name("bale-console".into());
        if thread.spawn(run).is_err() {
            _ = self.answer.set(failed());
        }
    }

    /// None while it isn't known.
    pub fn known(&self) -> Option<&T> {
        self.answer.get()
    }

    /// Waits until it is known. Only after [`Self::begin`], and never on the UI thread.
    pub fn wait(&self) -> &T {
        self.answer.wait()
    }
}
