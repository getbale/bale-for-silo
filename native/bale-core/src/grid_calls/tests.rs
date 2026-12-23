//! What the comparison with C# (GridFeedTests.cs) does not see.

use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok, widths};
use crate::test_http::TestServer;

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
