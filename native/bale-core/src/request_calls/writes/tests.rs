use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::api;
use crate::request_calls::memory::Features;
use crate::request_calls::memory::tests::request;
use crate::test_http::{Reply, Request, TestServer};
use serde_json::{Value, json};

/// When the request that waits last changed.
const UPDATED: &str = "2026-01-01T00:00:00Z";

/// The own requests: one that waits, one that failed.
fn own() -> [Value; 2] {
    [
        json!({ "id": "p/1", "media_type": "series", "tmdb_id": 8, "status": "pending", "outcome": "active", "updated_at": UPDATED }),
        json!({ "id": "f/1", "media_type": "movie", "tmdb_id": 9, "status": "failed", "outcome": "failed" }),
    ]
}

/// The memory of a viewer who may do everything.
fn memory() -> RequestsMemory {
    let memory = RequestsMemory::default();
    let viewer = memory.viewer(1).unwrap();
    let mut state = viewer.state().unwrap();
    state.set_features(Features {
        enabled: true,
        follow: true,
        remove: true,
    });
    let own = own().map(|json| Arc::new(request(json)));
    state.keep_list(own.into(), 0, Instant::now());
    drop(state);
    memory
}

fn ids(memory: &RequestsMemory) -> Vec<String> {
    let viewer = memory.viewer(1).unwrap();
    let state = viewer.state().unwrap();
    state.own().iter().map(|own| own.id().to_owned()).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Create,
    Cancel,
    Remove,
}

const PRESSES: [Press; 3] = [Press::Create, Press::Cancel, Press::Remove];

fn of_request(viewer: u64, id: &str) -> RequestArguments {
    let id = id.to_owned();
    RequestArguments { viewer, id }
}

fn to_follow(media_type: &str, id: i64, on: bool) -> FollowArguments {
    FollowArguments {
        viewer: 1,
        media_type: media_type.into(),
        id,
        on,
    }
}

/// What the page asks for when the viewer presses the button.
fn press(
    press: Press,
    api: Api,
    memory: &RequestsMemory,
    viewer: u64,
) -> Result<Outcome, ApiError> {
    match press {
        Press::Create => {
            let title = NewRequest {
                backdrop_path: None,
                imdb_id: Some("tt7".into()),
                media_type: "movie".into(),
                overview: Some(String::new()),
                poster_path: Some("/p.jpg".into()),
                title: "T é".into(),
                tmdb_id: 7,
                tvdb_id: None,
                year: Some(2026),
            };
            create(api, memory, &CreateArguments { viewer, title })
        }
        Press::Cancel => cancel(api, memory, &of_request(viewer, "p/1")),
        Press::Remove => remove(api, memory, &of_request(viewer, "f/1")),
    }
}

fn pressed(
    press_: Press,
    server: &TestServer,
    memory: &RequestsMemory,
) -> Result<Outcome, ApiError> {
    press(press_, api(server, &Stop::default()), memory, 1)
}

fn sent(request: &Request) -> String {
    let body = String::from_utf8_lossy(&request.body);
    format!("{} {} {body}", request.method, request.target)
}

fn problem(status: u16, kind: &str) -> Reply {
    Reply::Full {
        status,
        headers: vec![("Retry-After".into(), "0".into())],
        body: json!({ "type": kind }).to_string().into_bytes(),
    }
}

/// What a proxy says instead of the server.
fn page(status: u16) -> Reply {
    Reply::Full {
        status,
        headers: Vec::new(),
        body: b"<html>".into(),
    }
}

/// The server's answer to a new request and to a cancellation.
fn answer(id: &str) -> Reply {
    Reply::ok(
        json!({ "id": id, "media_type": "movie", "tmdb_id": 7, "status": "pending", "outcome": "active" })
            .to_string()
            .into_bytes(),
    )
}

#[test]
fn a_change_is_sent_as_the_generated_client_sent_it() {
    let server = TestServer::start(|request| match &*request.method {
        "DELETE" => Reply::status(204),
        _ => answer("new"),
    });
    let memory = memory();
    for press in PRESSES {
        assert_eq!(pressed(press, &server, &memory).unwrap(), Outcome::Done);
    }
    let sent: Vec<_> = server.requests().iter().map(sent).collect();
    assert_eq!(
        sent,
        [
            "POST /api/v2/requests {\"imdb_id\":\"tt7\",\"media_type\":\"movie\",\"overview\":\"\",\
             \"poster_path\":\"/p.jpg\",\"title\":\"T é\",\"tmdb_id\":7,\"year\":2026}",
            "POST /api/v2/requests/p%2F1/cancel {}",
            "DELETE /api/v2/requests/f%2F1 ",
        ]
    );
    // The answers are known; the removed one is gone.
    assert_eq!(ids(&memory), ["p/1", "new"]);
}

#[test]
fn whatever_the_answer_a_press_sends_one_request() {
    type Answers = fn() -> Reply;
    // The answer, and what comes of the press: None for a refusal in the server's own words.
    let answers: [(&str, Answers, Option<Outcome>); 15] = [
        ("429", || problem(429, ""), None),
        (
            "429 with a problem",
            || problem(429, "/problems/limited"),
            None,
        ),
        ("500", || problem(500, ""), None),
        ("502", || problem(502, ""), Some(Outcome::Unconfirmed)),
        ("503", || problem(503, ""), Some(Outcome::Unconfirmed)),
        ("504", || problem(504, ""), Some(Outcome::Unconfirmed)),
        ("503 with a problem", || problem(503, "urn:busy"), None),
        // No words of the server's: these are a proxy's, whatever they say.
        (
            "502 with a problem",
            || problem(502, "urn:down"),
            Some(Outcome::Unconfirmed),
        ),
        (
            "504 with a problem",
            || problem(504, "urn:late"),
            Some(Outcome::Unconfirmed),
        ),
        ("520 with a problem", || problem(520, "urn:odd"), None),
        ("403 with a page", || page(403), Some(Outcome::Unconfirmed)),
        ("404 with a page", || page(404), Some(Outcome::Unconfirmed)),
        (
            "a dropped connection",
            || Reply::Drop,
            Some(Outcome::Unconfirmed),
        ),
        (
            "half a head",
            || Reply::PartialHead,
            Some(Outcome::Unconfirmed),
        ),
        ("401", || Reply::status(401), None),
    ];
    for (name, reply, outcome) in answers {
        for press in PRESSES {
            let server = TestServer::start(move |_| reply());
            let memory = memory();
            let result = pressed(press, &server, &memory);
            assert_eq!(server.requests().len(), 1, "{press:?}: {name}");
            match (&result, outcome) {
                (Ok(result), Some(outcome)) => assert_eq!(*result, outcome, "{press:?}: {name}"),
                (Err(error), None) => {
                    assert_eq!(
                        error.is_login_rejected(),
                        name == "401",
                        "{press:?}: {name}"
                    );
                }
                _ => panic!("{press:?}: {name}: {result:?}"),
            }
            assert_eq!(ids(&memory), ["p/1", "f/1"], "{press:?}: {name}");

            // A second press: only what may have been done is held, and never a removal, which can't be done twice.
            let is_held = outcome.is_some() && press != Press::Remove;
            let again = pressed(press, &server, &memory);
            let is_not_sent = matches!(again, Ok(Outcome::NotSent));
            assert_eq!(is_not_sent, is_held, "{press:?}: {name}");
            assert_eq!(server.requests().len(), if is_held { 1 } else { 2 });
        }
    }
}

#[test]
fn only_the_servers_own_words_are_passed_on() {
    let words = |button: Press, status: u16| {
        let server = TestServer::start(move |_| problem(status, "urn:words"));
        match pressed(button, &server, &memory()) {
            Err(ApiError::Refused(refusal)) => {
                assert_eq!(refusal.status, status);
                refusal.problem.kind
            }
            other => panic!("{button:?}: {status}: {other:?}"),
        }
    };
    for button in PRESSES {
        for status in [400, 403, 422, 429, 500, 503] {
            assert_eq!(words(button, status).as_deref(), Some("urn:words"));
        }
        for status in [402, 405, 410, 501, 520, 530] {
            assert_eq!(words(button, status), None, "{button:?}: {status}");
        }
    }
    // A request without a body can't be too large.
    assert!(words(Press::Create, 413).is_some() && words(Press::Remove, 413).is_none());
}

#[test]
fn a_redirect_to_nowhere_is_an_answer_without_content() {
    for status in [301, 302, 304] {
        for button in PRESSES {
            let server = TestServer::start(move |_| Reply::status(status));
            let outcome = pressed(button, &server, &memory()).unwrap();
            let is_removal = button == Press::Remove;
            let expected = [Outcome::Unconfirmed, Outcome::Done][usize::from(is_removal)];
            assert_eq!(outcome, expected, "{button:?}: {status}");
            assert_eq!(server.requests().len(), 1);
        }
    }
}

#[test]
fn an_answer_without_the_request_in_it_confirms_nothing() {
    for body in [
        "",
        "null",
        "<html>",
        "{}",
        r#"{"id": "n", "media_type": "movie", "tmdb_id": 0, "status": "pending", "outcome": "active"}"#,
    ] {
        for press in [Press::Create, Press::Cancel] {
            let server = TestServer::start(move |_| Reply::ok(body.into()));
            let memory = memory();
            let outcome = pressed(press, &server, &memory);
            assert_eq!(outcome.unwrap(), Outcome::Unconfirmed, "{body}");
            assert_eq!(server.requests().len(), 1);
        }
    }
}

#[test]
fn a_server_that_was_never_reached_did_nothing() {
    let api = Api {
        // Nothing listens on port 9 of this machine.
        server: "http://127.0.0.1:9",
        headers: &[],
        stop: &Stop::default(),
    };
    let memory = memory();
    for button in PRESSES {
        for _ in 0..2 {
            let result = press(button, api, &memory, 1);
            let failure = Failure::Refused;
            assert!(
                matches!(&result, Err(ApiError::NoAnswer(found)) if *found == failure),
                "{button:?}: {result:?}"
            );
        }
    }
}

#[test]
fn a_removal_says_when_the_request_was_gone_or_had_changed() {
    let outcome = |status, kind: &'static str| {
        let server = TestServer::start(move |_| problem(status, kind));
        let memory = memory();
        let outcome = pressed(Press::Remove, &server, &memory).ok();
        (outcome, ids(&memory).len())
    };
    assert_eq!(outcome(404, ""), (Some(Outcome::Gone), 1));
    assert_eq!(
        outcome(404, "/problems/not_found"),
        (Some(Outcome::Gone), 1)
    );
    assert_eq!(
        outcome(409, "/problems/conflict"),
        (Some(Outcome::Changed), 2)
    );
    assert_eq!(
        outcome(409, "urn:silo:conflict"),
        (Some(Outcome::Changed), 2)
    );
    assert_eq!(outcome(409, "/problems/busy"), (None, 2));
}

#[test]
fn what_the_memory_does_not_allow_is_not_sent() {
    let server = TestServer::start(|_| answer("new"));
    let memory = memory();
    let stop = Stop::default();
    let api = api(&server, &stop);
    let by_id = |id: &str| of_request(1, id);
    // Neither is a request of that kind, and nobody has the last one.
    for id in ["f/1", "x"] {
        assert_eq!(cancel(api, &memory, &by_id(id)).unwrap(), Outcome::NotSent);
    }
    for id in ["p/1", "x"] {
        assert_eq!(remove(api, &memory, &by_id(id)).unwrap(), Outcome::NotSent);
    }
    let viewer = memory.viewer(1).unwrap();
    viewer.state().unwrap().set_features(Features::default());
    for press in PRESSES {
        assert_eq!(pressed(press, &server, &memory).unwrap(), Outcome::NotSent);
    }
    let followed = follow(api, &memory, &to_follow("movie", 7, true)).unwrap();
    assert!(followed.outcome == Outcome::NotSent && followed.request.is_none());
    assert_eq!(server.requests().len(), 0);
}

#[test]
fn a_change_under_way_is_not_made_again() {
    let memory = Arc::new(memory());
    let refused = Arc::new(AtomicUsize::new(0));
    let (inner, count) = (Arc::clone(&memory), Arc::clone(&refused));
    // While the server has the first press, the viewer presses again.
    let server = TestServer::start(move |request| {
        let (button, nowhere) = match (&*request.method, request.path()) {
            ("DELETE", _) => (Press::Remove, Reply::status(500)),
            (_, "/api/v2/requests") => (Press::Create, Reply::status(500)),
            _ => (Press::Cancel, Reply::status(500)),
        };
        let api = Api {
            server: "http://127.0.0.1:9",
            headers: &[],
            stop: &Stop::default(),
        };
        if matches!(press(button, api, &inner, 1), Ok(Outcome::NotSent)) {
            count.fetch_add(1, Ordering::Relaxed);
        }
        nowhere
    });
    for press in PRESSES {
        assert!(pressed(press, &server, &memory).is_err());
    }
    assert_eq!(refused.load(Ordering::Relaxed), 3);
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn a_call_of_a_viewer_who_left_sends_nothing_and_its_late_answer_counts_for_nothing() {
    let server = TestServer::start(|_| answer("new"));
    let memory = Arc::new(memory());
    memory.viewer(2).unwrap();
    for press in PRESSES {
        let result = pressed(press, &server, &memory);
        assert!(matches!(result, Err(ApiError::Stopped)), "{press:?}");
    }
    assert_eq!(server.requests().len(), 0);

    for button in PRESSES {
        for reply in [|| answer("new"), || Reply::Drop, || Reply::status(401)] {
            let memory = Arc::new(super::tests::memory());
            let inner = Arc::clone(&memory);
            let server = TestServer::start(move |_| {
                inner.viewer(2).unwrap();
                reply()
            });
            let result = pressed(button, &server, &memory);
            assert!(matches!(result, Err(ApiError::Stopped)), "{button:?}");
            assert_eq!(server.requests().len(), 1);
            let viewer = memory.viewer(2).unwrap();
            assert!(viewer.state().unwrap().own().is_empty());
        }
    }
}

#[test]
fn a_call_stopped_while_the_server_has_it_holds_its_button() {
    for button in PRESSES {
        let stop = Arc::new(Stop::default());
        let stopped = Arc::clone(&stop);
        let server = TestServer::start(move |_| {
            stopped.stop();
            answer("new")
        });
        let memory = memory();
        let result = press(button, api(&server, &stop), &memory, 1);
        assert!(
            matches!(result, Err(ApiError::Stopped)),
            "{button:?}: {result:?}"
        );
        // Stopped before it began: nothing goes out, and nothing more is held.
        let result = press(button, api(&server, &stop), &memory, 1);
        let is_held = matches!(result, Ok(Outcome::NotSent));
        assert_eq!(is_held, button != Press::Remove, "{button:?}: {result:?}");
        assert_eq!(server.requests().len(), 1);
    }
}

#[test]
fn a_follow_says_how_the_title_stands_and_is_repeated_by_a_busy_server() {
    let busy = AtomicUsize::new(0);
    let server = TestServer::start(move |request| {
        if busy.fetch_add(1, Ordering::Relaxed) == 0 {
            return problem(503, "");
        }
        match &*request.method {
            "DELETE" => Reply::status(204),
            _ => Reply::ok(br#"{ "state": "pending", "following": true, "download": {} }"#.into()),
        }
    });
    let memory = memory();
    let ask = |on| {
        let arguments = to_follow("series", 8, on);
        let followed = follow(api(&server, &Stop::default()), &memory, &arguments).unwrap();
        (followed.outcome, followed.request)
    };
    let followed = MediaState {
        state: Some("pending".into()),
        following: Some(true),
        ..MediaState::default()
    };
    assert_eq!(ask(true), (Outcome::Done, Some(followed)));
    assert_eq!(ask(false), (Outcome::Done, None));
    let sent: Vec<_> = server.requests().iter().map(sent).collect();
    let path = "/api/v2/requests/follows/series/8 ";
    assert_eq!(
        sent,
        [
            format!("PUT {path}"),
            format!("PUT {path}"),
            format!("DELETE {path}")
        ]
    );
}

#[test]
fn a_follow_without_an_answer_to_it_fails() {
    let server = TestServer::start(|_| Reply::ok(br#"{ "state": "pending" }"#.into()));
    let arguments = to_follow("movie", 7, true);
    let followed = follow(api(&server, &Stop::default()), &memory(), &arguments);
    let Err(ApiError::Invalid(message)) = followed else {
        panic!("a follow without its state");
    };
    assert_eq!(
        message,
        "The server returned an incomplete follow response."
    );
}
