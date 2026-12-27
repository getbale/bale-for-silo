use std::sync::mpsc;
use std::thread;

use serde_json::json;

use super::*;
use crate::landing_calls::tests::{api, ok};
use crate::test_http::{Reply, Request, TestServer};

/// An episode of a series, and a movie.
fn library(request: &Request) -> Reply {
    let id = request.path().rsplit('/').next().unwrap();
    ok(match id {
        "movie" => {
            json!({ "content_id": id, "type": "movie", "versions": [{ "file_id": "1" }] })
        }
        "episode" => {
            json!({ "content_id": id, "type": "episode", "series_id": "series", "season_number": 2 })
        }
        "series" => json!({ "content_id": id, "type": "series" }),
        _ => return Reply::status(404),
    })
}

fn title_of(id: &str) -> TitleArguments {
    serde_json::from_value(json!({ "id": id, "backdrop_width": 1920 })).unwrap()
}

/// The titles the server was asked for.
fn asked(server: &TestServer) -> Vec<String> {
    let requests = server.requests().into_iter();
    let ids = requests.map(|request| request.path().rsplit('/').next().unwrap().to_owned());
    ids.collect()
}

#[test]
fn a_title_read_lately_is_not_read_again() {
    let server = TestServer::start(library);
    let (memory, stop) = (TitleMemory::default(), Stop::default());
    let api = api(&server, &stop);
    let first = memory.title(api, &title_of("movie")).unwrap();
    let second = memory.title(api, &title_of("movie")).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(asked(&server), ["movie"]);

    // What another library lists, or another viewer has watched, isn't the same.
    let elsewhere = TitleArguments {
        library_id: Some("7".to_owned()),
        ..title_of("movie")
    };
    memory.title(api, &elsewhere).unwrap();
    let headers = [("x-profile-id".to_owned(), "other".to_owned())];
    let other = Api {
        headers: &headers,
        ..api
    };
    memory.title(other, &title_of("movie")).unwrap();
    assert_eq!(asked(&server).len(), 3);
}

#[test]
fn a_title_is_kept_for_five_minutes_and_the_oldest_makes_room() {
    let mut state = State::default();
    let key = |number: usize| Key {
        profile: None,
        id: number.to_string(),
        library: None,
    };
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    assert!(state.entry(&key(0), start).1);
    assert!(!state.entry(&key(0), at(299)).1);
    assert!(state.entry(&key(0), at(300)).1);

    for number in 1..CAPACITY {
        assert!(state.entry(&key(number), at(300 + number as u64)).1);
    }
    assert_eq!(state.kept.len(), CAPACITY);
    // One that is there already takes no other's place.
    state.keep(key(1), OnceLock::new(), at(400));
    assert_eq!(state.kept.len(), CAPACITY);
    state.entry(&key(CAPACITY), at(401));
    assert_eq!(state.kept.len(), CAPACITY);
    assert!(!state.kept.contains_key(&key(0)) && state.kept.contains_key(&key(1)));
}

#[test]
fn a_failed_read_is_made_again() {
    let server = TestServer::start(library);
    let (memory, stop) = (TitleMemory::default(), Stop::default());
    for _ in 0..2 {
        let missing = memory.title(api(&server, &stop), &title_of("gone"));
        assert!(matches!(missing, Err(ApiError::Refused(refusal)) if refusal.status == 404));
    }
    assert_eq!(asked(&server), ["gone", "gone"]);
}

/// A server that answers when it is told to, and says when it was asked.
fn slow_library() -> (TestServer, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (arrived, asked) = mpsc::channel();
    let (go, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let server = TestServer::start(move |request| {
        arrived.send(()).unwrap();
        gate.lock().unwrap().recv().unwrap();
        library(request)
    });
    (server, asked, go)
}

#[test]
fn who_asks_meanwhile_waits_for_the_same_answer() {
    let (server, arrived, go) = slow_library();
    let (memory, first, second) = (TitleMemory::default(), Stop::default(), Stop::default());
    let read = |stop: &Stop| {
        memory
            .title(api(&server, stop), &title_of("movie"))
            .unwrap()
    };
    thread::scope(|scope| {
        let one = scope.spawn(|| read(&first));
        arrived.recv().unwrap();
        // The page that asked first is gone.
        first.stop();
        let other = scope.spawn(|| read(&second));
        go.send(()).unwrap();
        assert!(Arc::ptr_eq(&one.join().unwrap(), &other.join().unwrap()));
    });
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_dropped_title_is_read_again_and_one_on_its_way_is_not_kept() {
    let (server, arrived, go) = slow_library();
    let (memory, stop) = (TitleMemory::default(), Stop::default());
    let read = || {
        memory
            .title(api(&server, &stop), &title_of("movie"))
            .unwrap()
    };
    for drop_it in [&(|| memory.forget("movie")) as &dyn Fn(), &|| {
        memory.forget_all()
    }] {
        thread::scope(|scope| {
            let old = scope.spawn(read);
            arrived.recv().unwrap();
            drop_it();
            go.send(()).unwrap();
            old.join().unwrap();
        });
        go.send(()).unwrap();
        read();
        arrived.recv().unwrap();
        memory.forget("another");
        read();
        memory.forget_all();
    }
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn a_title_as_it_is_now_is_read_until_nothing_changes_meanwhile() {
    let memory = TitleMemory::default();
    let writer = memory.clone();
    let write = Mutex::new(Some(memory.begin_flag()));
    let server = TestServer::start(move |request| {
        // The write ends while the title is read for the first time.
        write.lock().unwrap().take();
        library(request)
    });
    let stop = Stop::default();
    let title = memory.title_now(api(&server, &stop), &title_of("movie"));
    assert_eq!(title.unwrap().content_id, "movie");
    assert_eq!(server.requests().len(), 2);
    assert_eq!(writer.changes(), 2);
}

#[test]
fn a_page_is_read_ahead_with_the_series_it_becomes() {
    for (id, read) in [
        ("movie", vec!["movie"]),
        ("episode", vec!["episode", "series"]),
    ] {
        let server = TestServer::start(library);
        let (memory, stop) = (TitleMemory::default(), Stop::default());
        let api = api(&server, &stop);
        memory.read_page_ahead(api, &title_of(id)).unwrap();
        assert_eq!(asked(&server), read);
        for title in &read {
            memory.title(api, &title_of(title)).unwrap();
        }
        assert_eq!(asked(&server), read);
    }
}

#[test]
fn the_titles_of_a_state_are_kept_unless_something_was_dropped_meanwhile() {
    let playing = Some("episode".to_owned());
    let arguments = StateArguments::for_page("series".to_owned(), None, playing, Vec::new(), None);
    for forgets in [false, true] {
        let memory = TitleMemory::default();
        let other = memory.clone();
        let server = TestServer::start(move |request| {
            if forgets {
                other.forget_all();
            }
            library(request)
        });
        let stop = Stop::default();
        let api = api(&server, &stop);
        memory.title_state(api, &arguments).unwrap();
        for id in ["series", "episode"] {
            memory.title(api, &title_of(id)).unwrap();
        }
        assert_eq!(asked(&server).len(), if forgets { 4 } else { 2 });
    }
}

#[test]
fn a_write_counts_from_its_begin_to_its_end() {
    let server = TestServer::start(library);
    let (memory, stop) = (TitleMemory::default(), Stop::default());
    let read = || {
        memory
            .title(api(&server, &stop), &title_of("movie"))
            .unwrap()
    };
    for begin in [TitleMemory::begin_flag, TitleMemory::begin_track] {
        read();
        let before = memory.changes();
        let write = begin(&memory);
        assert_eq!(memory.changes(), before + 1);
        read();
        drop(write);
        assert_eq!(memory.changes(), before + 2);
    }
    read();
    assert_eq!(asked(&server).len(), 3);
    memory.note_change();
    assert_eq!(memory.changes(), 5);
}

/// What changes of an episode may show on its series' page, and the other way round.
#[test]
fn a_write_leaves_no_title_as_it_was_whichever_it_is_about() {
    let server = TestServer::start(library);
    let (memory, stop) = (TitleMemory::default(), Stop::default());
    let titles = ["series", "episode", "movie"];
    let read_all = || {
        for id in titles {
            let title = memory.title(api(&server, &stop), &title_of(id));
            title.unwrap();
        }
    };
    read_all();
    read_all();
    assert_eq!(asked(&server), titles);
    drop(memory.begin_flag());
    read_all();
    assert_eq!(asked(&server), [titles, titles].concat());
}

/// How long a wait that has nothing to wait for may take.
const SOON: Duration = Duration::from_millis(500);

#[test]
fn a_read_waits_for_the_writes_that_began_before_it_only() {
    let memory = TitleMemory::default();
    for begin in [TitleMemory::begin_flag, TitleMemory::begin_track] {
        let before = begin(&memory);
        thread::scope(|scope| {
            let (settled, is_settled) = mpsc::channel();
            let waiting = &memory;
            scope.spawn(move || {
                waiting.settle();
                settled.send(()).unwrap();
            });
            assert!(is_settled.recv_timeout(Duration::from_millis(50)).is_err());
            let _later = begin(&memory);
            drop(before);
            is_settled.recv_timeout(SOON).unwrap();
        });
    }
}

#[test]
fn a_read_does_not_wait_for_long() {
    let memory = TitleMemory::default();
    let _flag = memory.begin_flag();
    let start = Instant::now();
    // A start of the player depends on the tracks alone.
    memory.settle_tracks();
    assert!(start.elapsed() < SOON);
    memory.settle();
    assert!(start.elapsed() >= SETTLE);
}

#[test]
fn a_start_of_the_player_waits_for_the_track_choices_on_their_way() {
    let memory = TitleMemory::default();
    let choice = memory.begin_track();
    thread::scope(|scope| {
        let (settled, is_settled) = mpsc::channel();
        let waiting = &memory;
        scope.spawn(move || {
            waiting.settle_tracks();
            settled.send(()).unwrap();
        });
        assert!(is_settled.recv_timeout(Duration::from_millis(50)).is_err());
        drop(choice);
        is_settled.recv_timeout(SOON).unwrap();
    });
    // One that never ends, or two, hold it up only once.
    let _never = (memory.begin_track(), memory.begin_track());
    let start = Instant::now();
    memory.settle_tracks();
    assert!((SETTLE..SETTLE + SOON).contains(&start.elapsed()));
}

#[test]
fn track_choices_go_one_after_the_other() {
    let memory = TitleMemory::default();
    let flag = memory.begin_flag();
    let (first, second) = (memory.begin_track(), memory.begin_track());
    // Nothing is in their way.
    flag.wait_for_turn();
    first.wait_for_turn();
    thread::scope(|scope| {
        let (turn, has_turn) = mpsc::channel();
        scope.spawn(move || {
            second.wait_for_turn();
            turn.send(()).unwrap();
        });
        assert!(has_turn.recv_timeout(Duration::from_millis(50)).is_err());
        drop(first);
        has_turn.recv_timeout(SOON).unwrap();
    });
}
