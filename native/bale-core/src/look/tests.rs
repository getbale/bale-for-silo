use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, mpsc};
use std::thread;

use serde_json::json;

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::test_http::{Reply, TestServer};

const CONFIG: &str = "/api/v2/settings/overlay-config";
const CHOSEN: &str = "/api/v2/settings/values/effective";
const RATINGS: &str = "/api/v2/capabilities/ratings";

/// A server that gives everyone these badges, and shows two ratings. It answers while `is_up`.
fn server(is_up: &Arc<AtomicBool>) -> TestServer {
    let is_up = Arc::clone(is_up);
    TestServer::start(move |request| match request.path() {
        _ if !is_up.load(Ordering::Relaxed) => Reply::status(500),
        CONFIG => ok(
            json!({ "enabled": false, "defaults": { "version": 2, "preset": "pill", "items": {} } }),
        ),
        CHOSEN => ok(json!({ "items": [] })),
        RATINGS => ok(
            json!({ "state": "available", "sources": [{ "source": "imdb" }, { "source": "tmdb" }] }),
        ),
        path => panic!("{path}"),
    })
}

fn up() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}

fn paths(server: &TestServer) -> Vec<String> {
    let requests = server.requests();
    let paths = requests.iter().map(|request| request.path().to_owned());
    let mut paths: Vec<_> = paths.collect();
    paths.sort();
    paths
}

/// As if the last read were long ago.
fn age(look: &LookMemory) {
    let mut state = look.state();
    assert!(matches!(state.badges, Reading::EndedAt(_)));
    state.badges = Reading::EndedAt(Instant::now().checked_sub(FRESH).unwrap());
}

#[test]
fn what_is_read_is_there_for_every_page() {
    let (look, server, stop) = (LookMemory::default(), server(&up()), Stop::default());
    assert_eq!(look.known(), (0, Look::default()));
    look.read_ratings(api(&server, &stop)).unwrap();
    look.read_badges(api(&server, &stop), true).unwrap();
    let (version, known) = look.known();
    assert_eq!(version, 2);
    assert_eq!(known.ratings, ["imdb", "tmdb"]);
    let badges = known.badges.unwrap();
    assert!(!badges.enabled);
    assert_eq!(badges.source, "server-default");
    assert_eq!(paths(&server), [RATINGS, CONFIG, CHOSEN]);
}

#[test]
fn the_badges_are_not_read_twice_within_a_minute() {
    let is_up = up();
    let (look, server, stop) = (LookMemory::default(), server(&is_up), Stop::default());
    look.read_badges(api(&server, &stop), false).unwrap();
    look.read_badges(api(&server, &stop), false).unwrap();
    // Without a profile nobody has chosen anything.
    assert_eq!(paths(&server), [CONFIG]);
    age(&look);
    is_up.store(false, Ordering::Relaxed);
    assert!(look.read_badges(api(&server, &stop), false).is_err());
    look.read_badges(api(&server, &stop), false).unwrap();
    assert_eq!(paths(&server).len(), 2);
}

#[test]
fn what_was_known_still_counts_when_it_cannot_be_read() {
    let is_up = up();
    let (look, server, stop) = (LookMemory::default(), server(&is_up), Stop::default());
    look.read_ratings(api(&server, &stop)).unwrap();
    look.read_badges(api(&server, &stop), false).unwrap();
    let before = look.known();
    age(&look);
    is_up.store(false, Ordering::Relaxed);
    assert!(look.read_ratings(api(&server, &stop)).is_err());
    assert!(look.read_badges(api(&server, &stop), false).is_err());
    assert_eq!(look.known(), before);
}

#[test]
fn without_any_answer_there_are_bales_own_badges_and_no_ratings() {
    let (look, server, stop) = (
        LookMemory::default(),
        server(&Arc::default()),
        Stop::default(),
    );
    assert!(look.read_ratings(api(&server, &stop)).is_err());
    assert_eq!(look.version(), 0);
    assert!(look.read_badges(api(&server, &stop), true).is_err());
    let (version, known) = look.known();
    assert_eq!(version, 1);
    assert!(known.ratings.is_empty());
    let badges = known.badges.unwrap();
    assert!(badges.enabled);
    assert_eq!(badges.source, "built-in");
}

#[test]
fn the_same_answer_makes_no_other_version() {
    let (look, server, stop) = (LookMemory::default(), server(&up()), Stop::default());
    look.read_ratings(api(&server, &stop)).unwrap();
    look.read_badges(api(&server, &stop), false).unwrap();
    age(&look);
    look.read_ratings(api(&server, &stop)).unwrap();
    look.read_badges(api(&server, &stop), false).unwrap();
    assert_eq!(look.version(), 2);
}

#[test]
fn an_answer_for_a_viewer_who_left_counts_for_nothing() {
    let look = Arc::new(LookMemory::default());
    let left = Arc::clone(&look);
    let server = TestServer::start(move |request| {
        left.forget();
        match request.path() {
            RATINGS => ok(json!({ "state": "available", "sources": [{ "source": "imdb" }] })),
            _ => ok(json!({ "enabled": false })),
        }
    });
    let stop = Stop::default();
    look.read_ratings(api(&server, &stop)).unwrap();
    look.read_badges(api(&server, &stop), false).unwrap();
    assert_eq!(look.known(), (0, Look::default()));
    // The next viewer's are read at once.
    assert!(matches!(look.state().badges, Reading::Never));
}

#[test]
fn another_viewer_starts_with_nothing_known() {
    let (look, server, stop) = (LookMemory::default(), server(&up()), Stop::default());
    look.read_badges(api(&server, &stop), false).unwrap();
    look.forget();
    assert_eq!(look.known(), (2, Look::default()));
    look.read_badges(api(&server, &stop), false).unwrap();
    assert!(look.known().1.badges.is_some());
}

#[test]
fn a_read_that_was_ended_can_be_made_again_at_once() {
    let (look, server, stop) = (LookMemory::default(), server(&up()), Stop::default());
    stop.stop();
    assert!(look.read_badges(api(&server, &stop), false).is_err());
    assert_eq!(look.known(), (0, Look::default()));
    look.read_badges(api(&server, &Stop::default()), false)
        .unwrap();
    assert!(look.known().1.badges.is_some());
}

/// A server that says when it is asked for the badges, and answers once the sender says so.
fn holding() -> (TestServer, mpsc::Receiver<()>, Sender<()>) {
    let (is_asked, asked) = channel();
    let (go, wait) = channel();
    let wait = Mutex::new((is_asked, wait));
    let server = TestServer::start(move |_| {
        let (is_asked, wait) = &*wait.lock().unwrap();
        is_asked.send(()).unwrap();
        _ = wait.recv_timeout(Duration::from_secs(5));
        ok(json!({ "enabled": false }))
    });
    (server, asked, go)
}

#[test]
fn whoever_asks_while_they_are_read_waits_for_that() {
    let (look, (server, asked, go)) = (LookMemory::default(), holding());
    let stop = Stop::default();
    thread::scope(|scope| {
        let first = scope.spawn(|| look.read_badges(api(&server, &stop), false));
        asked.recv().unwrap();
        let second = scope.spawn(|| look.read_badges(api(&server, &stop), false));
        thread::sleep(STOP_CHECK * 2);
        assert!(!second.is_finished());
        go.send(()).unwrap();
        second.join().unwrap().unwrap();
        assert!(look.known().1.badges.is_some());
        first.join().unwrap().unwrap();
    });
    assert_eq!(paths(&server), [CONFIG]);
}

#[test]
fn the_wait_ends_when_it_is_stopped_and_when_another_viewer_comes() {
    let (look, (server, asked, go)) = (LookMemory::default(), holding());
    let (stop, stopped) = (Stop::default(), Stop::default());
    stopped.stop();
    thread::scope(|scope| {
        let first = scope.spawn(|| look.read_badges(api(&server, &stop), false));
        asked.recv().unwrap();
        let answer = look.read_badges(api(&server, &stopped), false);
        assert!(matches!(answer, Err(ApiError::Stopped)));
        let second = scope.spawn(|| look.read_badges(api(&server, &stop), false));
        thread::sleep(STOP_CHECK * 2);
        look.forget();
        second.join().unwrap().unwrap();
        go.send(()).unwrap();
        first.join().unwrap().unwrap();
    });
    assert_eq!(paths(&server), [CONFIG]);
    assert!(look.known().1.badges.is_none());
}
