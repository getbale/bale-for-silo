use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use super::*;
use crate::landing_calls::tests::ok;
use crate::test_http::{Reply, TestServer};
use serde_json::json;

fn lookup(id: &str) -> Lookup {
    Lookup::movie(id)
}

fn detail(wide: &str) -> Detail {
    Detail::with_wide(wide)
}

fn login(profile: &str) -> Vec<(String, String)> {
    vec![("x-profile-id".into(), profile.into())]
}

struct Session {
    server: TestServer,
    memory: ArtMemory,
}

impl Session {
    fn new(handler: impl Fn(&crate::test_http::Request) -> Reply + Send + Sync + 'static) -> Self {
        Self {
            server: TestServer::start(handler),
            memory: ArtMemory::default(),
        }
    }

    fn read(&self, profile: &str, id: &str, stop: &Stop) -> Result<Option<Detail>, ApiError> {
        let headers = login(profile);
        let api = Api {
            server: &self.server.base,
            headers: &headers,
            stop,
        };
        self.memory.read(api, &lookup(id))
    }

    fn known(&self, profile: &str, id: &str) -> Option<Detail> {
        let headers = login(profile);
        let api = Api {
            server: "https://s",
            headers: &headers,
            stop: &Stop::default(),
        };
        self.memory.known(api, &lookup(id))
    }
}

/// Runs `calls` at once; they have all begun a while before `then` runs.
fn at_once<T: Send>(calls: usize, call: impl Fn() -> T + Sync, then: impl FnOnce()) -> Vec<T> {
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..calls).map(|_| scope.spawn(&call)).collect();
        std::thread::sleep(Duration::from_millis(150));
        then();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    })
}

/// A gate the server's answers wait behind.
fn gate() -> (mpsc::Sender<()>, impl Fn() + Send + Sync) {
    let (open, closed) = mpsc::channel::<()>();
    let closed = Mutex::new(closed);
    (open, move || {
        let _ = closed.lock().unwrap().recv();
    })
}

#[test]
fn a_detail_wanted_by_several_calls_is_read_once() {
    let (open, wait) = gate();
    let session = Session::new(move |_| {
        wait();
        ok(json!({ "backdrop_url": "https://art.example/w" }))
    });
    let found = at_once(
        3,
        || session.read("p", "m", &Stop::default()).unwrap(),
        || drop(open),
    );
    assert_eq!(
        found,
        [(); 3].map(|()| Some(detail("https://art.example/w")))
    );
    assert_eq!(session.server.requests().len(), 1);
    assert_eq!(
        session.known("p", "m"),
        Some(detail("https://art.example/w"))
    );
}

#[test]
fn a_failure_is_shared_but_not_remembered() {
    let (open, wait) = gate();
    let session = Session::new(move |_| {
        wait();
        Reply::status(500)
    });
    let found = at_once(
        2,
        || session.read("p", "m", &Stop::default()).unwrap(),
        || drop(open),
    );
    assert_eq!(found, [None, None]);
    assert_eq!(session.server.requests().len(), 1);
    assert_eq!(session.read("p", "m", &Stop::default()).unwrap(), None);
    assert_eq!(session.server.requests().len(), 2);
}

#[test]
fn a_waiting_call_asks_itself_when_the_first_one_was_stopped() {
    let (open, wait) = gate();
    let asked = AtomicUsize::new(0);
    let session = Session::new(move |_| {
        if asked.fetch_add(1, Ordering::Relaxed) == 0 {
            wait();
        }
        ok(json!({ "backdrop_url": "https://art.example/w" }))
    });
    let (first, second) = (Stop::default(), Stop::default());
    std::thread::scope(|scope| {
        let stopped = scope.spawn(|| session.read("p", "m", &first));
        std::thread::sleep(Duration::from_millis(100));
        let waiting = scope.spawn(|| session.read("p", "m", &second));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(session.server.requests().len(), 1);
        first.stop();
        // A request under way notices the stop when its answer comes.
        drop(open);
        assert!(matches!(stopped.join().unwrap(), Err(ApiError::Stopped)));
        let found = waiting.join().unwrap().unwrap();
        assert_eq!(found, Some(detail("https://art.example/w")));
    });
    assert_eq!(session.server.requests().len(), 2);
}

#[test]
fn a_waiting_call_can_be_stopped() {
    let (open, wait) = gate();
    let session = Session::new(move |_| {
        wait();
        Reply::status(404)
    });
    let stop = Stop::default();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| session.read("p", "m", &Stop::default()));
        std::thread::sleep(Duration::from_millis(100));
        let waiting = scope.spawn(|| session.read("p", "m", &stop));
        std::thread::sleep(Duration::from_millis(100));
        stop.stop();
        assert!(matches!(waiting.join().unwrap(), Err(ApiError::Stopped)));
        drop(open);
        // Nothing there is an answer too.
        assert_eq!(first.join().unwrap().unwrap(), Some(Detail::default()));
    });
    assert_eq!(session.known("p", "m"), Some(Detail::default()));
}

#[test]
fn another_profile_empties_the_memory_and_a_late_answer_of_the_one_before_stays_out() {
    let (open, wait) = gate();
    let session = Session::new(move |request| {
        let mut headers = request.headers.iter();
        let profile = headers.find(|(name, _)| name.eq_ignore_ascii_case("x-profile-id"));
        let profile = profile.unwrap().1.clone();
        if profile == "a" && request.path().ends_with("/late") {
            wait();
        }
        ok(json!({ "backdrop_url": format!("https://art.example/{profile}") }))
    });
    let read = |profile: &str, id: &str| session.read(profile, id, &Stop::default()).unwrap();
    let of = |profile: &str| Some(detail(&format!("https://art.example/{profile}")));
    assert_eq!(read("a", "m"), of("a"));
    std::thread::scope(|scope| {
        let late = scope.spawn(|| read("a", "late"));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            read("b", "late"),
            of("b"),
            "its own answer, without waiting for the other"
        );
        drop(open);
        assert_eq!(late.join().unwrap(), of("a"));
    });
    assert_eq!(session.known("b", "late"), of("b"));
    assert_eq!(session.known("b", "m"), None);
    assert_eq!(session.known("a", "m"), None);
}

#[test]
fn the_memory_forgets_what_was_used_longest_ago() {
    let mut state = State::default();
    let key = |id: &str| (None, lookup(id));
    for id in 0..CAPACITY {
        state.keep(&key(&id.to_string()), detail("https://art.example/w"));
    }
    // Used now, and kept again.
    assert!(state.known(&None, &lookup("0"), 0).is_some());
    state.keep(&key("1"), detail("https://art.example/w"));
    state.keep(&key("new"), detail("https://art.example/w"));
    assert_eq!(state.kept.len(), CAPACITY);
    for (id, known) in [
        ("0", true),
        ("1", true),
        ("2", false),
        ("3", true),
        ("new", true),
    ] {
        assert_eq!(state.known(&None, &lookup(id), 0).is_some(), known, "{id}");
    }
}

#[test]
fn an_address_that_ran_out_is_read_again() {
    let mut state = State::default();
    state.keep(
        &(None, lookup("m")),
        detail("https://art.example/w?exp=100"),
    );
    assert!(state.known(&None, &lookup("m"), 99).is_some());
    assert!(state.known(&None, &lookup("m"), 100).is_none());
    assert!(state.kept.is_empty());
}

#[test]
fn a_login_the_server_refuses_ends_every_call_that_waits() {
    let session = Session::new(|_| Reply::status(401));
    let ended = at_once(2, || session.read("p", "m", &Stop::default()), || ());
    assert!(
        ended
            .iter()
            .all(|end| end.as_ref().is_err_and(ApiError::is_login_rejected))
    );
}
