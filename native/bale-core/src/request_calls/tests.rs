use super::memory::tests::request;
use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::settings_calls::tests::arguments;
use crate::test_http::{Reply, TestServer};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

fn read_status(server: &TestServer, memory: &RequestsMemory) -> Result<Status, ApiError> {
    let arguments = arguments(json!({ "viewer": 1 }));
    status(api(server, &Stop::default()), memory, &arguments)
}

fn features(memory: &RequestsMemory) -> Features {
    let viewer = memory.viewer(1).unwrap();
    viewer.state().unwrap().features()
}

#[test]
fn requests_are_on_only_when_the_server_says_so_three_times() {
    let on = json!({
        "requests_enabled": true, "allowed": true, "state": "available", "follow_supported": true,
        "remove_failed_supported": true,
    });
    let read = |answer: Value| {
        let server = TestServer::start(move |_| ok(answer.clone()));
        let memory = RequestsMemory::default();
        let status = read_status(&server, &memory).unwrap();
        let known = features(&memory);
        assert_eq!(server.requests()[0].target, "/api/v2/requests/status");
        let told = (
            status.enabled,
            status.follow_supported,
            status.remove_supported,
        );
        assert_eq!(told, (known.enabled, known.follow, known.remove));
        (told, status.summary)
    };
    assert_eq!(
        read(on.clone()),
        (
            (true, true, true),
            "requests_enabled=true, allowed=true, state=available, follow_supported=true, remove_failed_supported=true".into()
        )
    );
    for (key, value) in [
        ("requests_enabled", json!(false)),
        ("allowed", Value::Null),
        ("state", json!("not_configured")),
        ("state", json!("soon")),
    ] {
        let mut answer = on.clone();
        answer[key] = value;
        assert_eq!(read(answer).0, (false, false, false), "{key}");
    }
    assert_eq!(
        read(json!({ "requests_enabled": false, "state": " Not_Configured" })).1,
        "requests_enabled=false, allowed=null, state=not_configured, follow_supported=null, remove_failed_supported=null"
    );
    let mut answer = on;
    answer["follow_supported"] = json!("yes");
    answer["remove_failed_supported"] = json!(false);
    assert_eq!(read(answer).0, (true, false, false));
}

#[test]
fn a_status_that_cant_be_read_leaves_what_was_known() {
    let count = AtomicUsize::new(0);
    let server = TestServer::start(move |_| match count.fetch_add(1, Ordering::Relaxed) {
        0 => ok(json!({ "requests_enabled": true, "allowed": true, "state": "available" })),
        1 => Reply::status(204),
        2 => Reply::ok(b"<html>".to_vec()),
        _ => Reply::status(500),
    });
    let memory = RequestsMemory::default();
    assert!(read_status(&server, &memory).unwrap().enabled);
    let empty = read_status(&server, &memory);
    assert!(matches!(empty, Err(ApiError::Invalid(_))));
    assert!(matches!(
        read_status(&server, &memory),
        Err(ApiError::Unreadable)
    ));
    assert!(matches!(
        read_status(&server, &memory),
        Err(ApiError::Refused(_))
    ));
    assert!(features(&memory).enabled);
}

fn own(id: &str) -> Value {
    json!({ "id": id, "media_type": "movie", "tmdb_id": 7, "status": "pending", "outcome": "active" })
}

fn read_own(
    server: &TestServer,
    memory: &RequestsMemory,
    force: bool,
) -> Result<Vec<String>, ApiError> {
    let viewer = memory.viewer(1).unwrap();
    let list = own_requests::own_requests(api(server, &Stop::default()), &viewer, force)?;
    Ok(list.iter().map(|own| own.id().to_owned()).collect())
}

#[test]
fn the_own_list_is_read_to_its_end_and_counts_for_a_while() {
    let server = TestServer::start(|request| {
        let (items, next) = match request.target.as_str() {
            "/api/v2/requests/mine?limit=50" => (json!([own("a"), own("b")]), Some("x&y")),
            "/api/v2/requests/mine?cursor=x%26y&limit=50" => (json!([own("c")]), None),
            _ => return Reply::status(404),
        };
        ok(json!({ "items": items, "page": { "has_more": next.is_some(), "next_cursor": next } }))
    });
    let memory = RequestsMemory::default();
    assert_eq!(read_own(&server, &memory, false).unwrap(), ["a", "b", "c"]);
    assert_eq!(server.requests().len(), 2);
    assert_eq!(read_own(&server, &memory, false).unwrap(), ["a", "b", "c"]);
    assert_eq!(server.requests().len(), 2);
    read_own(&server, &memory, true).unwrap();
    assert_eq!(server.requests().len(), 4);
}

#[test]
fn an_incomplete_own_list_is_refused_and_not_kept() {
    let missing = |field: &str| {
        let mut own = own("a");
        own[field] = Value::Null;
        json!({ "items": [own], "page": { "has_more": false } })
    };
    let mut none = own("a");
    none["tmdb_id"] = json!(0);
    let incomplete = "The server returned an incomplete request list.";
    let pagination = "The server returned invalid request pagination.";
    let mut answers: Vec<(Value, &str)> = ["id", "media_type", "tmdb_id", "status", "outcome"]
        .map(|field| (missing(field), incomplete))
        .into();
    answers.extend([
        (json!({ "page": { "has_more": false } }), incomplete),
        (json!({ "items": [] }), incomplete),
        (json!({ "items": [], "page": {} }), incomplete),
        (
            json!({ "items": [none], "page": { "has_more": false } }),
            incomplete,
        ),
        (
            json!({ "items": [null], "page": { "has_more": false } }),
            incomplete,
        ),
        (
            json!({ "items": [], "page": { "has_more": true } }),
            pagination,
        ),
        (
            json!({ "items": [], "page": { "has_more": true, "next_cursor": "" } }),
            pagination,
        ),
        // The same place twice.
        (
            json!({ "items": [], "page": { "has_more": true, "next_cursor": "x" } }),
            pagination,
        ),
    ]);
    for (answer, expected) in answers {
        let shown = answer.to_string();
        let server = TestServer::start(move |_| ok(answer.clone()));
        let memory = RequestsMemory::default();
        let Err(ApiError::Invalid(message)) = read_own(&server, &memory, false) else {
            panic!("{shown}");
        };
        assert_eq!(message, expected, "{shown}");
        let viewer = memory.viewer(1).unwrap();
        assert!(!viewer.state().unwrap().list_counts(Instant::now()));
    }
}

#[test]
fn a_list_without_an_end_is_given_up() {
    let count = AtomicUsize::new(0);
    let server = TestServer::start(move |_| {
        let next = count.fetch_add(1, Ordering::Relaxed).to_string();
        ok(json!({ "items": [], "page": { "has_more": true, "next_cursor": next } }))
    });
    let list = read_own(&server, &RequestsMemory::default(), false);
    let Err(ApiError::Invalid(message)) = list else {
        panic!("a list without an end");
    };
    assert_eq!(message, "The request list exceeded the page limit.");
    assert_eq!(server.requests().len(), 100);
}

#[test]
fn a_list_read_while_the_viewer_changed_something_is_dropped() {
    let memory = Arc::new(RequestsMemory::default());
    let inner = Arc::clone(&memory);
    let server = TestServer::start(move |_| {
        // The server made its answer; then a new request is confirmed.
        let viewer = inner.viewer(1).unwrap();
        viewer.state().unwrap().confirm(request(own("new")));
        ok(json!({ "items": [own("old")], "page": { "has_more": false } }))
    });
    assert_eq!(read_own(&server, &memory, false).unwrap(), ["new"]);
    // It doesn't count as read, so the next one asks again.
    read_own(&server, &memory, false).unwrap();
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn a_read_for_a_viewer_who_left_ends_and_leaves_nothing() {
    let memory = Arc::new(RequestsMemory::default());
    let inner = Arc::clone(&memory);
    let server = TestServer::start(move |_| {
        inner.viewer(2).unwrap();
        ok(json!({ "items": [own("a")], "page": { "has_more": true, "next_cursor": "x" } }))
    });
    let list = read_own(&server, &memory, false);
    assert!(matches!(list, Err(ApiError::Stopped)));
    assert_eq!(server.requests().len(), 1);
    let viewer = memory.viewer(2).unwrap();
    assert!(viewer.state().unwrap().own().is_empty());
}

fn read_list(server: &TestServer, memory: &RequestsMemory) -> Result<RequestsPage, ApiError> {
    let arguments = arguments(json!({ "viewer": 1 }));
    list(api(server, &Stop::default()), memory, &arguments)
}

/// Answers the read of the own requests with `own` and every other one with `other`.
fn beside_the_own_list(
    own: impl Fn() -> Reply + Send + Sync + 'static,
    other: impl Fn() -> Reply + Send + Sync + 'static,
) -> TestServer {
    TestServer::start(move |request| {
        if request.target.starts_with("/api/v2/requests/mine") {
            own()
        } else {
            other()
        }
    })
}

fn no_requests() -> Reply {
    ok(json!({ "items": [], "page": { "has_more": false } }))
}

fn rows(page: &RequestsPage) -> Value {
    serde_json::from_slice(&page.answer("rows", b"null").unwrap().unwrap()).unwrap()
}

#[test]
fn the_list_is_made_of_the_shelves_and_the_own_requests_read_anew() {
    let shelf = json!({ "key": "new", "title": "New", "results": [{ "media_type": "movie", "tmdb_id": 8 }] });
    let server = beside_the_own_list(
        || ok(json!({ "items": [own("a")], "page": { "has_more": false } })),
        move || ok(json!({ "items": [shelf.clone()], "row_order": [{ "key": "new" }] })),
    );
    let memory = RequestsMemory::default();
    for reads in 1..=2 {
        let page = read_list(&server, &memory).unwrap();
        assert_eq!(
            rows(&page),
            json!([{ "key": "mine", "cards": 1 }, { "key": "discover:new", "cards": 1 }])
        );
        let mut targets: Vec<_> = server.requests().iter().map(|r| r.target.clone()).collect();
        targets.sort();
        targets.dedup();
        assert_eq!(
            targets,
            [
                "/api/v2/requests/discover",
                "/api/v2/requests/mine?limit=50"
            ]
        );
        assert_eq!(server.requests().len(), 2 * reads);
    }
}

#[test]
fn a_read_passes_only_the_servers_own_words_on() {
    for (status, has_words) in [(403, true), (500, true), (502, false), (520, false)] {
        let server = TestServer::start(move |_| Reply::Full {
            status,
            headers: Vec::new(),
            body: json!({ "detail": "Words" }).to_string().into_bytes(),
        });
        let memory = RequestsMemory::default();
        let errors = [
            read_status(&server, &memory).err(),
            read_list(&server, &memory).err(),
            read_title(&server, &memory, false).err(),
        ];
        for error in errors {
            let Some(ApiError::Refused(refusal)) = error else {
                panic!("{status}: {error:?}");
            };
            assert_eq!(
                (refusal.status, refusal.problem.detail.is_some()),
                (status, has_words)
            );
        }
    }
}

#[test]
fn shelves_that_miss_something_are_refused() {
    for discovery in [
        json!({}),
        json!({ "items": [{ "key": "new" }] }),
        json!({ "items": [{ "key": " ", "results": [] }] }),
        json!({ "items": [{ "key": "new", "results": [] }, null] }),
    ] {
        let shown = discovery.to_string();
        let server = beside_the_own_list(no_requests, move || ok(discovery.clone()));
        let page = read_list(&server, &RequestsMemory::default());
        let Err(ApiError::Invalid(message)) = page else {
            panic!("{shown}");
        };
        assert_eq!(message, "The server returned incomplete request discovery.");
    }
}

#[test]
fn a_refused_login_counts_before_the_other_reads_error() {
    let refused = |status| move || Reply::status(status);
    let status = |own, discovery| {
        let server = beside_the_own_list(refused(own), refused(discovery));
        match read_list(&server, &RequestsMemory::default()) {
            Err(ApiError::Refused(refusal)) => refusal.status,
            other => panic!("{:?}", other.map(|_| ())),
        }
    };
    assert_eq!(status(401, 404), 401);
    assert_eq!(status(404, 401), 401);
    // Else the shelves' error comes first.
    assert_eq!(status(404, 403), 403);
    let server = beside_the_own_list(refused(404), || ok(json!({ "items": [] })));
    let page = read_list(&server, &RequestsMemory::default());
    assert!(matches!(page, Err(ApiError::Refused(_))));
}

fn read_title(
    server: &TestServer,
    memory: &RequestsMemory,
    force: bool,
) -> Result<RequestDetailPage, ApiError> {
    let arguments = arguments(json!({ "viewer": 1, "type": "movie", "id": 7, "force": force }));
    title(api(server, &Stop::default()), memory, &arguments)
}

fn detail() -> Value {
    json!({ "media_type": "movie", "tmdb_id": 7, "title": "T", "request": { "requestable": true } })
}

/// What the page's first button says.
fn button(page: &RequestDetailPage) -> Value {
    let options = json!({ "days": {}, "submitting": false, "cancelling": false, "alert": null });
    let drawn = page.answer("draw", options.to_string().as_bytes());
    let drawn: Value = serde_json::from_slice(&drawn.unwrap().unwrap()).unwrap();
    drawn["actions"][0]["label"].clone()
}

#[test]
fn a_title_comes_with_the_viewers_own_request_for_it() {
    let server = beside_the_own_list(
        || ok(json!({ "items": [own("a")], "page": { "has_more": false } })),
        || ok(detail()),
    );
    let memory = RequestsMemory::default();
    let targets = |from: usize| {
        let requests = server.requests();
        let targets = requests[from..].iter().map(|r| r.target.clone());
        targets.collect::<Vec<_>>()
    };
    let page = read_title(&server, &memory, false).unwrap();
    assert_eq!(button(&page), "Requested · Pending");
    let (of_title, mine) = (
        "/api/v2/requests/detail/movie/7",
        "/api/v2/requests/mine?limit=50",
    );
    assert_eq!(targets(0), [of_title, mine]);
    read_title(&server, &memory, false).unwrap();
    assert_eq!(targets(2), [of_title]);
    read_title(&server, &memory, true).unwrap();
    assert_eq!(targets(3), [of_title, mine]);
}

#[test]
fn a_title_does_without_the_own_list_but_not_without_a_login() {
    let read = |status| {
        let server = beside_the_own_list(move || Reply::status(status), || ok(detail()));
        read_title(&server, &RequestsMemory::default(), true)
    };
    assert_eq!(button(&read(404).unwrap()), "Request");
    assert!(matches!(read(401), Err(ApiError::Refused(refusal)) if refusal.status == 401));
}

#[test]
fn a_title_that_isnt_the_one_asked_for_is_refused() {
    for (name, value) in [
        ("tmdb_id", json!(8)),
        ("media_type", json!("Movie")),
        ("title", json!(" ")),
        ("title", Value::Null),
        ("request", Value::Null),
    ] {
        let mut answer = detail();
        answer[name] = value;
        let server = beside_the_own_list(no_requests, move || ok(answer.clone()));
        let page = read_title(&server, &RequestsMemory::default(), true);
        let Err(ApiError::Invalid(message)) = page else {
            panic!("{name}");
        };
        assert_eq!(message, "The server returned incomplete request details.");
        assert_eq!(server.requests().len(), 1);
    }
}

#[test]
fn a_page_read_for_a_viewer_who_left_never_opens() {
    let memory = Arc::new(RequestsMemory::default());
    let inner = Arc::clone(&memory);
    let server = beside_the_own_list(no_requests, move || {
        inner.viewer(2).unwrap();
        ok(detail())
    });
    let title = read_title(&server, &memory, true);
    assert!(matches!(title, Err(ApiError::Stopped)));
    assert_eq!(server.requests().len(), 1);
    // The next one isn't even sent.
    let list = read_list(&server, &memory);
    assert!(matches!(list, Err(ApiError::Stopped)));
    assert_eq!(server.requests().len(), 1);
}

#[cfg(feature = "debug-probes")]
#[test]
fn the_sample_page_offers_what_its_own_requests_allow() {
    let page = sample().unwrap();
    assert_eq!(
        rows(&page),
        json!([{ "key": "sample-mine", "cards": 5 }, { "key": "sample-trending", "cards": 4 }])
    );
    let card = |row, column| -> Value {
        let place = json!({ "row": row, "column": column }).to_string();
        let card = page.answer("card", place.as_bytes());
        serde_json::from_slice(&card.unwrap().unwrap()).unwrap()
    };
    let offers = [0, 1, 2, 3, 4].map(|column| {
        let card = card(0, column);
        (card["key"].clone(), card["offer"]["action"].clone())
    });
    let expected = [
        ("p1", json!("cancel")),
        ("d1", Value::Null),
        ("f1", json!("remove")),
        ("a1", Value::Null),
        ("x1", Value::Null),
    ];
    assert_eq!(offers, expected.map(|(key, action)| (json!(key), action)));
    assert_eq!(card(1, 3)["key"], "t4");
    let drawing = page.answer("draw", br#"{ "row": null, "cards": {} }"#);
    let drawing: Value = serde_json::from_slice(&drawing.unwrap().unwrap()).unwrap();
    let details = |row: usize| -> Vec<Value> {
        let cards = drawing["rows"][row]["cards"].as_array().unwrap().iter();
        cards.map(|card| card["hero"]["details"].clone()).collect()
    };
    assert_eq!(
        details(0),
        [
            "Requested · Pending",
            "Downloading",
            "Request failed · This title is no longer available",
            "In your library",
            "Declined",
        ]
    );
    let another = "Requested by another member";
    assert_eq!(details(1), ["", another, another, "In your library"]);
}
