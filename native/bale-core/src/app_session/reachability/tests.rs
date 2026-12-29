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

/// What a monitor said each time something changed, and whether the server was back.
type Told = Arc<Mutex<Vec<(Reached, bool)>>>;

const GONE: (Reached, bool) = (Reached::No, false);
const BACK: (Reached, bool) = (Reached::Yes, true);
const STILL_THERE: (Reached, bool) = (Reached::Yes, false);
const LEFT: (Reached, bool) = (Reached::Unknown, false);

fn monitor(waits: Waits) -> (Arc<Reachability>, Server, Told) {
    let (ask, asked) = channel();
    let ask = Mutex::new(ask);
    let probe = move |_: &Stop| {
        let (answer, answered) = channel();
        ask.lock().unwrap().send(answer).unwrap();
        answered.recv().unwrap_or(false)
    };
    let told = Told::default();
    let itself = Arc::<Mutex<std::sync::Weak<Reachability>>>::default();
    let (tell, of) = (told.clone(), itself.clone());
    let changed = move |is_back| {
        if let Some(monitor) = of.lock().unwrap().upgrade() {
            tell.lock().unwrap().push((monitor.reached(), is_back));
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

fn wait_until(is_so: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !is_so() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// It tells a moment after it knows.
fn wait_until_told(told: &Told, all: &[(Reached, bool)]) {
    let end = Instant::now() + Duration::from_secs(10);
    while *told.lock().unwrap() != all {
        assert!(Instant::now() < end, "{:?}", told.lock().unwrap());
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
fn one_question_at_a_time_and_the_app_may_come_and_go_meanwhile() {
    let (monitor, server, told) = monitor(Waits {
        reachable: NEVER,
        unreachable: NEVER,
    });
    monitor.start();
    let first = server.is_asked();
    for _ in 0..2 {
        monitor.stop();
        monitor.start();
    }
    server.is_left_alone();
    first.send(false).unwrap();
    server.is_asked().send(true).unwrap();
    wait_until_told(&told, &[LEFT, LEFT, BACK]);
    server.is_left_alone();
    monitor.end();
}

#[test]
fn a_server_is_back_once_after_every_silence() {
    let (monitor, server, told) = monitor(Waits {
        reachable: SOON,
        unreachable: SOON,
    });
    monitor.start();
    for answer in [true, true, false, false, true, true] {
        server.is_asked().send(answer).unwrap();
    }
    let all = [BACK, STILL_THERE, GONE, GONE, BACK, STILL_THERE];
    wait_until_told(&told, &all);
    monitor.end();
}

#[test]
fn a_call_without_an_answer_has_the_server_asked_at_once() {
    let (monitor, server, told) = monitor(Waits {
        reachable: NEVER,
        unreachable: NEVER,
    });
    // Off the screen nobody asks.
    monitor.got_no_answer();
    monitor.start();
    server.is_asked().send(true).unwrap();
    wait_until_told(&told, &[BACK]);
    server.is_left_alone();
    monitor.got_no_answer();
    let on_its_way = server.is_asked();
    monitor.got_no_answer();
    on_its_way.send(false).unwrap();
    wait_until_told(&told, &[BACK, GONE]);
    // One that is known to be gone has its own time.
    monitor.got_no_answer();
    server.is_left_alone();
    monitor.end();
}

#[test]
fn a_server_that_is_there_after_all_is_back_but_not_time_and_again() {
    let (monitor, server, told) = monitor(Waits {
        reachable: NEVER,
        unreachable: NEVER,
    });
    monitor.start();
    server.is_asked().send(true).unwrap();
    wait_until_told(&told, &[BACK]);
    for _ in 0..2 {
        monitor.got_no_answer();
        server.is_asked().send(true).unwrap();
        server.is_left_alone();
    }
    wait_until_told(&told, &[BACK, BACK, STILL_THERE]);
    pass(&monitor, BETWEEN_DOUBTS);
    monitor.got_no_answer();
    server.is_asked().send(true).unwrap();
    wait_until_told(&told, &[BACK, BACK, STILL_THERE, BACK]);
    monitor.end();
}

/// A film or a page that failed again just after it was given another try.
#[test]
fn what_failed_again_within_the_minute_is_told_of_a_return_after_it() {
    let (monitor, server, told) = monitor(Waits {
        reachable: SOON,
        unreachable: SOON,
    });
    let answers = |answer: bool, all: &[(Reached, bool)]| {
        server.is_asked().send(answer).unwrap();
        wait_until_told(&told, all);
    };
    monitor.start();
    answers(true, &[BACK]);
    monitor.got_no_answer();
    monitor.got_no_answer();
    answers(true, &[BACK, BACK]);
    answers(true, &[BACK, BACK, STILL_THERE]);
    pass(&monitor, BETWEEN_DOUBTS);
    answers(true, &[BACK, BACK, STILL_THERE, BACK]);
    pass(&monitor, BETWEEN_DOUBTS);
    answers(true, &[BACK, BACK, STILL_THERE, BACK, STILL_THERE]);
    monitor.end();
}

/// A page whose call never gets an answer from a server that is there: every return has it read, and it fails again.
#[test]
fn what_keeps_failing_comes_to_rest() {
    let (monitor, server, told) = monitor(Waits {
        reachable: SOON,
        unreachable: SOON,
    });
    let returns = |answers: usize| {
        told.lock().unwrap().clear();
        for told_by_then in 1..=answers {
            server.is_asked().send(true).unwrap();
            wait_until(|| told.lock().unwrap().len() == told_by_then);
            if told.lock().unwrap().ends_with(&[BACK]) {
                monitor.got_no_answer();
            }
            pass(&monitor, BETWEEN_DOUBTS);
        }
        told.lock()
            .unwrap()
            .iter()
            .filter(|told| **told == BACK)
            .count()
    };
    monitor.start();
    // The first answer of all, and three doubts.
    assert_eq!(returns(8), 1 + 3);
    monitor.got_no_answer();
    assert_eq!(returns(3), 0);
    pass(&monitor, ROW_ENDS_AFTER);
    monitor.got_no_answer();
    assert_eq!(returns(8), 3);
    monitor.end();
}

#[test]
fn a_server_that_was_gone_is_back_at_its_first_answer_only() {
    let (monitor, server, told) = monitor(Waits {
        reachable: SOON,
        unreachable: SOON,
    });
    let answers = |answer: bool, all: &[(Reached, bool)]| {
        server.is_asked().send(answer).unwrap();
        wait_until_told(&told, all);
    };
    monitor.start();
    answers(true, &[BACK]);
    monitor.got_no_answer();
    monitor.got_no_answer();
    answers(false, &[BACK, GONE]);
    answers(true, &[BACK, GONE, BACK]);
    pass(&monitor, BETWEEN_DOUBTS);
    answers(true, &[BACK, GONE, BACK, STILL_THERE]);
    monitor.end();
}

/// So much time since the last doubt.
fn pass(monitor: &Reachability, time: Duration) {
    let mut state = monitor.state();
    if state.doubted.is_some() {
        state.doubted = Instant::now().checked_sub(time);
    }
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
    monitor.got_no_answer();
    server.is_left_alone();
    // Back on screen it starts afresh.
    monitor.start();
    server.is_asked().send(true).unwrap();
    wait_until_told(&told, &[LEFT, BACK]);
    monitor.stop();
    assert_eq!(monitor.reached(), Reached::Unknown);
    assert_eq!(*told.lock().unwrap(), [LEFT, BACK, LEFT]);
}

#[test]
fn a_server_that_was_left_says_nothing_any_more() {
    let (old, server, told) = monitor(Waits::default());
    old.start();
    let late = server.is_asked();
    old.end();
    late.send(true).unwrap();
    old.start();
    old.got_no_answer();
    server.is_left_alone();
    assert_eq!(old.reached(), Reached::Unknown);
    // Once: that nothing is known any more.
    assert_eq!(*told.lock().unwrap(), [LEFT]);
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
    let monitor = Reachability::new(Box::new(probe), Box::new(|_| {}), Waits::default());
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
