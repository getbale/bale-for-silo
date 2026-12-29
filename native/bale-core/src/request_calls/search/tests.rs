use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};

use super::super::memory::tests::request;
use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::test_http::{Reply, TestServer};

fn asked(query: &str, kind: Option<&str>, page: i64) -> SearchArguments {
    SearchArguments {
        viewer: 1,
        query: query.into(),
        kind: kind.map(str::to_owned),
        page,
    }
}

fn title(id: i64) -> Value {
    json!({
        "media_type": "movie", "tmdb_id": id, "title": format!("Title {id}"), "year": 2020,
        "poster_path": format!("/{id}.jpg"), "availability": "unavailable", "request": { "requestable": true },
    })
}

/// A title with these fields in place of its own.
fn with(id: i64, fields: Value) -> Value {
    let mut title = title(id);
    let fields = fields.as_object().unwrap().clone();
    title.as_object_mut().unwrap().extend(fields);
    title
}

fn requested(id: i64, state: &str, by_viewer: bool) -> Value {
    with(
        id,
        json!({ "request": { "state": state, "status": state, "requested_by_viewer": by_viewer } }),
    )
}

/// What a server that finds `results` gives, in `pages` pages.
fn found(results: Value, pages: i64) -> Result<FoundTitles, ApiError> {
    found_with(&RequestsMemory::default(), results, pages)
}

fn found_with(
    memory: &RequestsMemory,
    results: Value,
    pages: i64,
) -> Result<FoundTitles, ApiError> {
    let answer = json!({ "page": 1, "total_pages": pages, "total_results": 9, "results": results });
    let server = TestServer::start(move |_| ok(answer.clone()));
    search(api(&server, &Stop::default()), memory, &asked("a", None, 1))
}

fn titles(pages: impl IntoIterator<Item = FoundTitles>) -> RequestableTitles {
    let mut titles = RequestableTitles::default();
    for page in pages {
        titles.add(page);
    }
    titles
}

fn ids(titles: &RequestableTitles) -> Vec<i64> {
    titles.cards().map(|card| card.id.tmdb_id).collect()
}

#[test]
fn the_server_is_asked_for_a_page_of_the_kind() {
    let server = TestServer::start(|_| ok(json!({ "total_pages": 3, "results": [] })));
    let memory = RequestsMemory::default();
    let has_more = |arguments: SearchArguments| {
        let stop = Stop::default();
        let api = api(&server, &stop);
        search(api, &memory, &arguments).unwrap().has_more()
    };
    assert!(has_more(asked("a & b", None, 1)));
    assert!(has_more(asked("ab", Some("movie"), 2)));
    assert!(!has_more(asked("ab", Some("series"), 3)));
    let requests = server.requests();
    let targets: Vec<_> = requests.iter().map(|r| r.target.as_str()).collect();
    assert_eq!(
        targets,
        [
            "/api/v2/requests/search?q=a%20%26%20b&media_type=all&page=1",
            "/api/v2/requests/search?q=ab&media_type=movie&page=2",
            "/api/v2/requests/search?q=ab&media_type=series&page=3",
        ]
    );
}

#[test]
fn a_title_of_the_library_is_left_out_by_its_availability_alone() {
    let page = found(
        json!([
            title(1),
            with(2, json!({ "availability": "available" })),
            // More seasons are on their way.
            with(
                3,
                json!({ "availability": "available", "request": { "state": "processing" } })
            ),
            with(
                4,
                json!({ "availability": "partially_available", "library_content_id": "x" })
            ),
            with(5, json!({ "media_type": "audiobook" })),
            with(6, json!({ "title": " " })),
            with(0, json!({})),
            null,
            requested(7, "pending", false),
        ]),
        1,
    );
    assert_eq!(ids(&titles([page.unwrap()])), [1, 4, 7]);
}

#[test]
fn an_answer_without_a_list_is_refused() {
    let page = found(Value::Null, 1);
    assert!(matches!(page, Err(ApiError::Invalid(_))));
    for status in [409, 500] {
        let server = TestServer::start(move |_| Reply::status(status));
        let stop = Stop::default();
        let api = api(&server, &stop);
        let page = search(api, &RequestsMemory::default(), &asked("a", None, 1));
        assert!(matches!(page, Err(ApiError::Refused(refusal)) if refusal.status == status));
    }
}

#[test]
fn the_answer_for_a_viewer_who_left_counts_for_nobody() {
    let memory = Arc::new(RequestsMemory::default());
    let inner = Arc::clone(&memory);
    let server = TestServer::start(move |_| {
        inner.viewer(2).unwrap();
        ok(json!({ "total_pages": 1, "results": [title(1)] }))
    });
    let read = || {
        let stop = Stop::default();
        let api = api(&server, &stop);
        search(api, &memory, &asked("a", None, 1))
    };
    assert!(matches!(read(), Err(ApiError::Stopped)));
    // The next one isn't even sent.
    assert!(matches!(read(), Err(ApiError::Stopped)));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_page_adds_only_what_is_new() {
    let page = |ids: &[i64]| found(ids.iter().map(|&id| title(id)).collect(), 9).unwrap();
    let mut titles = RequestableTitles::default();
    assert_eq!(titles.add(page(&[1, 2, 1])), 2);
    assert_eq!(titles.add(page(&[2, 3])), 1);
    assert_eq!(titles.add(page(&[3, 1])), 0);
    assert_eq!(ids(&titles), [1, 2, 3]);
    assert_eq!(titles.index_of("tmdb:movie:3"), Some(2));
    // A movie and a series can have the same number.
    let series = found(json!([with(1, json!({ "media_type": "series" }))]), 1);
    assert_eq!(titles.add(series.unwrap()), 1);
}

#[test]
fn what_the_page_shows_as_a_result_goes() {
    let page = found(
        json!([
            title(1),
            with(
                2,
                json!({ "availability": "partially_available", "library_content_id": "x" })
            ),
            with(
                3,
                json!({ "availability": "partially_available", "library_content_id": "y" })
            ),
        ]),
        1,
    );
    let mut titles = titles([page.unwrap()]);
    titles.leave_out(&HashSet::from(["x", "z"]));
    assert_eq!(ids(&titles), [1, 3]);
}

/// The words of the requests under way, as the server's answer has them.
fn words(titles: &RequestableTitles) -> Vec<Option<String>> {
    let every = 0..titles.count();
    every
        .map(|index| Some(titles.under_way(index)?.detail_title()))
        .collect()
}

#[test]
fn only_a_request_of_the_viewers_own_that_is_under_way_counts() {
    let page = found(
        json!([
            requested(1, "pending", true),
            requested(2, "pending", false),
            requested(3, "processing", true),
            requested(4, "declined", true),
            requested(5, "failed", true),
            title(6),
        ]),
        1,
    );
    let expected = ["Requested · Pending", "", "On the way", "", "", ""];
    let expected = expected.map(|words| (!words.is_empty()).then(|| words.to_owned()));
    assert_eq!(words(&titles([page.unwrap()])), expected);
}

fn own(id: i64, state: &str, outcome: &str) -> Value {
    json!({
        "id": format!("r{id}"), "media_type": "movie", "tmdb_id": id, "state": state, "status": "pending",
        "outcome": outcome, "library_content_id": (state == "available").then_some("lib"),
    })
}

#[test]
fn a_request_sent_or_cancelled_since_shows_at_once() {
    let memory = RequestsMemory::default();
    let results = json!([title(1), requested(2, "pending", true), title(3)]);
    let titles = titles([found_with(&memory, results, 1).unwrap()]);
    let pending = Some("Requested · Pending".to_owned());
    assert_eq!(words(&titles), [None, pending.clone(), None]);

    let viewer = memory.viewer(1).unwrap();
    let confirm = |own| viewer.state().unwrap().confirm(request(own));
    confirm(own(1, "pending", "active"));
    assert_eq!(words(&titles), [pending.clone(), pending.clone(), None]);
    confirm(own(2, "cancelled", "cancelled"));
    assert_eq!(words(&titles), [pending.clone(), None, None]);
    // Its page opens in the library once the memory says that it is there.
    assert_eq!(titles.library(2), None);
    confirm(own(3, "available", "completed"));
    assert_eq!(titles.library(2).as_deref(), Some("lib"));
    assert_eq!(words(&titles), [pending, None, None]);
    // Another viewer: the page is over, and stays as it was read.
    memory.viewer(2).unwrap();
    assert_eq!(words(&titles)[0], None);
}

#[test]
fn a_search_is_newer_than_the_list_of_requests_read_before_it() {
    let memory = RequestsMemory::default();
    let viewer = memory.viewer(1).unwrap();
    let keep = |own: Vec<Value>| {
        let own = own.into_iter().map(|own| Arc::new(request(own)));
        let mut state = viewer.state().unwrap();
        let writes = state.writes();
        state.keep_list(own.collect(), writes, Instant::now());
    };
    keep(vec![own(1, "pending", "active")]);
    let results = json!([requested(1, "declined", true)]);
    let titles = titles([found_with(&memory, results, 1).unwrap()]);
    assert_eq!(words(&titles), [None]);
    // Read again since.
    keep(vec![own(1, "pending", "active")]);
    assert_eq!(words(&titles).iter().flatten().count(), 1);
}

#[test]
fn whether_requests_are_on_is_said_for_one_viewer() {
    let memory = RequestsMemory::default();
    assert!(!memory.are_on(0) && !memory.are_on(1));
    let viewer = memory.viewer(1).unwrap();
    assert!(!memory.are_on(1));
    let features = super::super::memory::Features {
        enabled: true,
        ..Default::default()
    };
    viewer.state().unwrap().set_features(features);
    assert!(memory.are_on(1) && !memory.are_on(2));
}
