//! One probe at a time: two that take memory, play a sample or hold the sound would measure each other.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Default)]
pub struct ProbeGate(AtomicBool);

/// The gate is free again once this is gone.
pub struct Probing<'a>(&'a ProbeGate);

impl ProbeGate {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// None: a probe runs already.
    pub fn begin(&self) -> Option<Probing<'_>> {
        self.take().then(|| Probing(self))
    }

    /// As [`Self::begin`], for the host's probes, one of which may end after its answer. False: a probe runs already.
    pub fn take(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }

    pub fn release(&self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Drop for Probing<'_> {
    fn drop(&mut self) {
        self.0.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_probe_runs_at_a_time() {
        let gate = ProbeGate::new();
        let first = gate.begin();
        assert!(first.is_some());
        assert!(gate.begin().is_none());
        assert!(!gate.take());
        drop(first);
        assert!(gate.take());
        assert!(gate.begin().is_none());
        gate.release();
        assert!(gate.begin().is_some());
    }
}
