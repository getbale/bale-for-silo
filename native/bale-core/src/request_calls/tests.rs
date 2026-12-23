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
