//! What the comparison with C# (GridFeedTests.cs) does not see.

mod lists;
mod persons;

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok, widths};
use crate::test_http::{Reply, Request, TestServer};

fn arguments(source: Value, after: Option<&Continuation>, shown: Option<&str>) -> PageArguments {
    let arguments = json!({ "widths": widths(), "source": source, "after": after, "shown": shown });
    PageArguments::deserialize(arguments).unwrap()
}

fn read(server: &TestServer, arguments: &PageArguments) -> Result<GridAnswer, ApiError> {
    page(api(server, &Stop::default()), arguments)
}

fn section(id: &str) -> Value {
    json!({ "kind": "section", "section_id": id, "library_id": null, "media_scope": null })
}

fn one_more() -> TestServer {
    TestServer::start(|request| {
        let is_first = !request.target.contains("cursor=");
        let (id, next) = if is_first { ("a", "n") } else { ("b", "") };
        ok(json!({ "items": [{ "content_id": id, "type": "movie" }],
            "page": { "has_more": is_first, "next_cursor": next } }))
    })
}

#[test]
fn a_next_belongs_to_its_query_and_widths() {
    let server = one_more();
    let first = read(&server, &arguments(section("x"), None, None)).unwrap();
    let next = first.facts.next.as_ref();
    let foreign = [
        arguments(section("y"), next, None),
        arguments(json!({ "kind": "history" }), next, None),
        PageArguments {
            widths: Widths::deserialize(
                json!({ "poster": 9, "backdrop": 2, "logo": 3, "still": 4 }),
            )
            .unwrap(),
            ..arguments(section("x"), next, None)
        },
    ];
    for arguments in foreign {
        let answer = read(&server, &arguments);
        assert!(matches!(answer, Err(ApiError::OtherQuery)));
    }
    assert_eq!(server.requests().len(), 1);
    let second = read(&server, &arguments(section("x"), next, None)).unwrap();
    assert!(second.facts.next.is_none());
}

#[test]
fn a_stop_ends_the_loop_between_two_reads() {
    let stop = Arc::new(Stop::default());
    let stopped = stop.clone();
    let server = TestServer::start(move |_| {
        stopped.stop();
        ok(json!({ "items": [{ "content_id": "a", "type": "ebook" }],
            "page": { "has_more": true, "next_cursor": "n" } }))
    });
    let answer = page(api(&server, &stop), &arguments(section("x"), None, None));
    assert!(matches!(answer, Err(ApiError::Stopped)));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn the_same_answers_make_no_second_page() {
    let server = one_more();
    let first = read(&server, &arguments(section("x"), None, None)).unwrap();
    assert!(!first.facts.unchanged && first.page.is_some());
    let digest = Some(first.facts.digest.as_str());
    let again = read(&server, &arguments(section("x"), None, digest)).unwrap();
    assert!(again.facts.unchanged && again.page.is_none());
    // It still says how to go on.
    assert!(again.facts.next.is_some());
    let other = read(&server, &arguments(section("y"), None, digest)).unwrap();
    assert!(!other.facts.unchanged);
}

/// History's second page depends on the titles of the first.
#[test]
fn historys_earlier_titles_are_part_of_the_digest() {
    let server = one_more();
    let history = || json!({ "kind": "history" });
    let first = read(&server, &arguments(history(), None, None)).unwrap();
    let mut next = first.facts.next.unwrap();
    assert_eq!(next.ids, BTreeSet::from(["a".to_owned()]));
    let second = read(&server, &arguments(history(), Some(&next), None)).unwrap();
    let digest = Some(second.facts.digest.as_str());
    let again = read(&server, &arguments(history(), Some(&next), digest)).unwrap();
    assert!(again.facts.unchanged);
    next.ids.insert("b".to_owned());
    let hidden = read(&server, &arguments(history(), Some(&next), digest)).unwrap();
    assert!(!hidden.facts.unchanged);
}

/// A server that answers the requests for these paths only once `count` of them have arrived.
pub fn together(count: usize, paths: &'static [&str], answer: fn(&Request) -> Reply) -> TestServer {
    let arrived = (Mutex::new(0), Condvar::new());
    TestServer::start(move |request| {
        if paths.contains(&request.path()) {
            let mut number = arrived.0.lock().unwrap();
            *number += 1;
            arrived.1.notify_all();
            let wait = Duration::from_secs(10);
            let all = arrived.1.wait_timeout_while(number, wait, |n| *n < count);
            if all.unwrap().1.timed_out() {
                return Reply::status(400);
            }
        }
        answer(request)
    })
}

const CAPABILITIES: &str = "/api/v2/catalog/search/capabilities";
const PEOPLE: &str = "/api/v2/catalog/people";
const LIBRARIES: &str = "/api/v2/user/libraries";
const TITLES: &str = "/api/v2/catalog";

fn call<A: serde::de::DeserializeOwned, R: Serialize>(
    server: &TestServer,
    call: fn(Api, &A) -> Result<R, ApiError>,
    arguments: Value,
) -> Result<Value, ApiError> {
    let arguments = serde_json::from_value(arguments).unwrap();
    let result = call(api(server, &Stop::default()), &arguments)?;
    Ok(serde_json::to_value(result).unwrap())
}

#[test]
fn both_scopes_of_people_are_read_at_once() {
    let server = together(2, &[PEOPLE], |request| match request.path() {
        CAPABILITIES => ok(json!({ "people_media_scope": true })),
        _ if request.target.contains("media_scope=video") => {
            ok(json!({ "items": [{ "id": "1", "name": "A" }] }))
        }
        _ => ok(json!({ "items": [{ "id": "2", "name": "B" }] })),
    });
    let arguments = json!({ "query": "x", "type": null, "show_audiobooks": true });
    let people = call(&server, search, arguments).unwrap();
    assert_eq!(people.as_array().unwrap().len(), 2);
}

#[test]
fn a_persons_media_types_are_read_at_once() {
    let server = together(5, &[LIBRARIES, TITLES], |request| match request.path() {
        LIBRARIES => ok(json!({ "items": [{ "type": "Music" }, { "type": "audiobooks" }] })),
        _ => ok(json!({ "total": 1 })),
    });
    let types = media_types(api(&server, &Stop::default()), "p", true).unwrap();
    let all = [
        None,
        Some("movie"),
        Some("series"),
        Some("audiobook"),
        Some("music"),
    ];
    assert_eq!(types, all);
}

/// What today's C# counts as "not found" when renewing the login didn't help either.
#[test]
fn a_rejected_login_ends_every_lookup() {
    let people = json!({ "query": "x", "type": null, "show_audiobooks": true });
    for rejected in [CAPABILITIES, PEOPLE, LIBRARIES, TITLES] {
        let server = TestServer::start(move |request| match request.path() {
            path if path == rejected => Reply::status(401),
            CAPABILITIES => ok(json!({ "people_media_scope": true })),
            _ => ok(json!({})),
        });
        let types = media_types(api(&server, &Stop::default()), "p", true);
        let answers = [
            call(&server, search, people.clone()).err(),
            types.err(),
            call(&server, resolve, json!({ "name": "x" })).err(),
        ];
        let ended = answers.map(|error| error.is_some_and(|error| error.is_login_rejected()));
        let expected = match rejected {
            CAPABILITIES => [true, false, false],
            PEOPLE => [true, false, true],
            _ => [false, true, false],
        };
        assert_eq!(ended, expected, "{rejected}");
    }
}
