use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

#[derive(Clone, Default)]
struct System(Arc<AtomicU32>);

impl System {
    fn waits(&self) -> Waiting {
        let told = Arc::clone(&self.0);
        Waiting::new(move || _ = told.fetch_add(1, Ordering::Relaxed))
    }

    fn told(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }
}

#[test]
fn each_leave_ends_once() {
    let (first, second) = (System::default(), System::default());
    let mut leaves = Leaves::default();
    let one = leaves.begin(first.waits());
    let two = leaves.begin(second.waits());
    assert_ne!(one, two);
    leaves.take(two).expect("it waits").end();
    assert_eq!((first.told(), second.told()), (0, 1));
    // Its number comes again, or one that never was.
    assert!(leaves.take(two).is_none() && leaves.take(99).is_none());
    leaves.take(one).expect("it waits").end();
    assert_eq!((first.told(), second.told()), (1, 1));
}

/// Such as work for a thread that takes none any more, or that ends in a panic.
#[test]
fn a_leave_that_gets_lost_ends_too() {
    let system = System::default();
    let waiting = system.waits();
    let work = move || waiting.end();
    drop(work);
    assert_eq!(system.told(), 1);

    let mut leaves = Leaves::default();
    leaves.begin(system.waits());
    drop(leaves);
    assert_eq!(system.told(), 2);
}
