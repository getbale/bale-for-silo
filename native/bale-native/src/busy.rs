//! One step at a time: what a step makes happen waits until it is done.

use std::cell::Cell;
use std::rc::Rc;

/// Whether a step is under way.
#[derive(Default)]
pub struct Steps(Rc<Cell<bool>>);

impl Steps {
    /// None: a step is under way.
    pub fn begin(&self) -> Option<Busy> {
        // Made only if it is needed: a `Busy` that goes ends the step.
        (!self.0.replace(true)).then(|| Busy(Rc::clone(&self.0)))
    }
}

/// While this lives, a step is under way.
pub struct Busy(Rc<Cell<bool>>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_comes_during_a_step_leaves_it_under_way() {
        let steps = Steps::default();
        let step = steps.begin();
        assert!(step.is_some());
        for _ in 0..3 {
            assert!(steps.begin().is_none());
        }
        drop(step);
        assert!(steps.begin().is_some());
    }
}
