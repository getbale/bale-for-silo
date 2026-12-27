use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use super::*;

/// Far longer than a test takes.
const NEVER: Duration = Duration::from_secs(600);
const SOON: Duration = Duration::from_millis(20);

/// A server whose answers the test gives, one by one.
struct Server {
    asked: Receiver<Sender<bool>>,
}

/// A monitor of it, and what it said when it told that something changed.
fn monitor(waits: Waits) -> (Arc<Reachability>, Server, Arc<Mutex<Vec<Reached>>>) {
    let (ask, asked) = channel();
    let ask = Mutex::new(ask);
    let probe = move |_: &Stop| {
        let (answer, answered) = channel();
        ask.lock().unwrap().send(answer).unwrap();
        answered.recv().unwrap_or(false)
    };
    let told = Arc::<Mutex<Vec<Reached>>>::default();
    let itself = Arc::<Mutex<std::sync::Weak<Reachability>>>::default();
    let (tell, of) = (told.clone(), itself.clone());
    let changed = move || {
        if let Some(monitor) = of.lock().unwrap().upgrade() {
            tell.lock().unwrap().push(monitor.reached());
        }
    };
    let monitor = Reachability::new(Box::new(probe), Box::new(changed), waits);
    *itself.lock().unwrap() = Arc::downgrade(&monitor);
    (monitor, Server { asked }, told)
}

impl Server {
    fn is_asked(&self) -> Sender<bool> {
        self.asked.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    fn is_left_alone(&self) {
        assert!(self.asked.recv_timeout(Duration::from_millis(80)).is_err());
    }
}

fn wait_for(monitor: &Reachability, reached: Reached) {
    let end = Instant::now() + Duration::from_secs(10);
    while monitor.reached() != reached {
        assert!(Instant::now() < end, "it never became {reached:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_server_is_asked_every_20_seconds_and_every_8_once_it_is_gone() {
    let waits = Waits::default();
    assert_eq!(waits.reachable, Duration::from_secs(20));
    assert_eq!(waits.unreachable, Duration::from_secs(8));
}

#[test]
fn it_asks_at_once_on_screen_and_again_after_a_while() {
    let (monitor, server, _) = monitor(Waits {
        reachable: SOON,
        unreachable: NEVER,
    });
    assert_eq!(monitor.reached(), Reached::Unknown);
    monitor.start();
    server.is_asked().send(true).unwrap();
    wait_for(&monitor, Reached::Yes);
    // On screen already: nobody asks twice.
    monitor.start();
    server.is_asked().send(false).unwrap();
    wait_for(&monitor, Reached::No);
    server.is_left_alone();
    monitor.end();
}

#[test]
fn a_server_that_is_gone_is_asked_sooner() {
    let (monitor, server, _) = monitor(Waits {
        reachable: NEVER,
        unreachable: SOON,
    });
    monitor.start();
    server.is_asked().send(false).unwrap();
    wait_for(&monitor, Reached::No);
    server.is_asked().send(true).unwrap();
    wait_for(&monitor, Reached::Yes);
    server.is_left_alone();
    monitor.end();
}

#[test]
fn only_the_newest_question_counts_and_those_between_are_not_asked() {
    let (monitor, server, told) = monitor(Waits {
        reachable: NEVER,
        unreachable: NEVER,
    });
    monitor.start();
    let first = server.is_asked();
    monitor.retry();
    monitor.retry();
    let waits_for_its_turn = || monitor.state().asked == 3;
    while !waits_for_its_turn() {
        std::thread::sleep(Duration::from_millis(1));
    }
    first.send(false).unwrap();
    server.is_asked().send(true).unwrap();
    wait_for(&monitor, Reached::Yes);
    server.is_left_alone();
    assert_eq!(*told.lock().unwrap(), [Reached::Yes]);
    monitor.end();
}

#[test]
fn an_answer_that_comes_after_the_app_left_the_screen_counts_for_nothing() {
    let (monitor, server, told) = monitor(Waits {
        reachable: NEVER,
        unreachable: NEVER,
    });
    monitor.start();
    let late = server.is_asked();
    monitor.stop();
    late.send(false).unwrap();
    server.is_left_alone();
    assert_eq!(monitor.reached(), Reached::Unknown);
    monitor.retry();
    server.is_left_alone();
    // Back on screen it starts afresh.
    monitor.start();
    server.is_asked().send(true).unwrap();
    wait_for(&monitor, Reached::Yes);
    // It says so a moment after it knows.
    while told.lock().unwrap().last() != Some(&Reached::Yes) {
        std::thread::sleep(Duration::from_millis(1));
    }
    monitor.stop();
    assert_eq!(monitor.reached(), Reached::Unknown);
    assert_eq!(
        *told.lock().unwrap(),
        [Reached::Unknown, Reached::Yes, Reached::Unknown]
    );
}

#[test]
fn a_server_that_was_left_says_nothing_any_more() {
    let (old, server, told) = monitor(Waits::default());
    old.start();
    let late = server.is_asked();
    old.end();
    late.send(true).unwrap();
    old.start();
    old.retry();
    server.is_left_alone();
    assert_eq!(old.reached(), Reached::Unknown);
    // Once: that nothing is known any more.
    assert_eq!(*told.lock().unwrap(), [Reached::Unknown]);
}

#[test]
fn leaving_the_screen_ends_the_question_on_its_way() {
    let was_stopped = Arc::<AtomicBool>::default();
    let asked = Arc::<AtomicUsize>::default();
    let (saw, count) = (was_stopped.clone(), asked.clone());
    let probe = move |stop: &Stop| {
        count.fetch_add(1, Ordering::SeqCst);
        saw.store(!stop.wait(NEVER), Ordering::SeqCst);
        false
    };
    let monitor = Reachability::new(Box::new(probe), Box::new(|| {}), Waits::default());
    monitor.start();
    while asked.load(Ordering::SeqCst) == 0 {
        std::thread::sleep(Duration::from_millis(1));
    }
    monitor.stop();
    let end = Instant::now() + Duration::from_secs(10);
    while !was_stopped.load(Ordering::SeqCst) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(monitor.reached(), Reached::Unknown);
}
