//! What the system waits for while Bale leaves the screen or is suspended. It has to hear exactly once each time that it
//! needn't wait any longer: too late and it ends Bale, never and it ends Bale too.

use std::collections::HashMap;

#[cfg(test)]
mod tests;

/// One time that the system waits. It hears of the end when this goes, wherever it is by then: also when what was to be done
/// failed, or never got to the window's thread.
pub struct Waiting(Option<Box<dyn FnOnce() + Send>>);

impl Waiting {
    /// `ends` tells the system.
    pub fn new(ends: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(ends)))
    }

    /// The system needn't wait any longer.
    pub fn end(self) {}
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(ends) = self.0.take() {
            ends();
        }
    }
}

/// The times that the window hears of, each with the number that comes back when it is over.
#[derive(Default)]
pub struct Leaves {
    last: u64,
    waiting: HashMap<u64, Waiting>,
}

impl Leaves {
    pub fn begin(&mut self, waiting: Waiting) -> u64 {
        self.last += 1;
        self.waiting.insert(self.last, waiting);
        self.last
    }

    /// Whoever asks ends it. None: it is over already.
    pub fn take(&mut self, leave: u64) -> Option<Waiting> {
        self.waiting.remove(&leave)
    }
}
