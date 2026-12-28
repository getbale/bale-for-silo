use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, sync_channel};
use std::time::Duration;

use super::*;

#[test]
fn a_film_given_up_during_a_step_goes_no_further() {
    for by in READERS {
        let steps = whole(by);
        for (place, &step) in steps.iter().enumerate() {
            for twist in [Twist::IsGivenUp, Twist::IsCutOff] {
                let mut film = Film::with(step, twist);
                let (mut order, went) = film.plays(by);
                assert_eq!(went, Err(Failure::Cancelled), "{by:?} {step:?}");
                assert!(!order.is_open());
                assert_eq!(film.opened(), steps[..=place], "{by:?}");
                assert_eq!(film.closes(&mut order), CLOSING);
            }
        }
    }
}

#[test]
fn a_film_given_up_before_it_opened_opens_nothing() {
    let mut film = Film::new();
    film.cancel.cancel();
    assert_eq!(film.plays(ReadBy::Packets).1, Err(Failure::Cancelled));
    assert!(film.did.is_empty());
}

#[test]
fn whoever_waits_hears_of_it_once() {
    let cancel = Cancel::default();
    let heard = Arc::new(AtomicU32::new(0));
    let hears = || {
        let heard = heard.clone();
        move || {
            heard.fetch_add(1, Ordering::Relaxed);
        }
    };
    cancel.when_cancelled(|| std::panic::resume_unwind(Box::new("pretended")));
    cancel.when_cancelled(hears());
    assert_eq!(heard.load(Ordering::Relaxed), 0);
    assert_eq!(cancel.flag().load(Ordering::Relaxed), 0);
    cancel.cancel();
    cancel.cancel();
    assert!(cancel.is_cancelled());
    assert_ne!(cancel.flag().load(Ordering::Relaxed), 0);
    assert_eq!(heard.load(Ordering::Relaxed), 1);
    // Too late to wait: at once.
    cancel.when_cancelled(hears());
    assert_eq!(heard.load(Ordering::Relaxed), 2);
}

#[test]
fn work_that_cant_be_interrupted_is_left_behind() {
    struct Reader(std::sync::mpsc::Sender<()>);
    impl Drop for Reader {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }
    let cancel = Arc::new(Cancel::default());
    let (goes_on, waits) = sync_channel::<()>(0);
    let (closed, is_closed) = channel();
    let gives_up = cancel.clone();
    let went = cancel.aside("late reader", move || {
        gives_up.cancel();
        let _ = waits.recv();
        Ok(Reader(closed))
    });
    assert_eq!(went.err(), Some(Failure::Cancelled));
    // Its server answers after all: the reader that nobody has is closed.
    assert!(is_closed.try_recv().is_err());
    let _ = goes_on.send(());
    assert_eq!(is_closed.recv_timeout(Duration::from_secs(10)), Ok(()));
}

#[test]
fn work_aside_gives_its_answer() {
    let cancel = Cancel::default();
    assert_eq!(cancel.aside("reader", || Ok(5)), Ok(5));
    let failed: Result<(), _> = cancel.aside("reader", || Err(Failure::RangeRefused));
    assert_eq!(failed, Err(Failure::RangeRefused));
    let panicked: Result<(), _> = cancel.aside("reader", || {
        std::panic::resume_unwind(Box::new("pretended"))
    });
    assert_eq!(panicked, Err(Failure::Panicked));
}
