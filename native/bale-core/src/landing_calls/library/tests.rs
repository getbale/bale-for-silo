//! What the comparison with C# (LandingFeedTests.Library.cs) does not see of the refills.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use super::super::tests::{api, ok, widths};
use super::*;
use crate::api::Stop;
use crate::test_http::{Reply, TestServer};

fn read(server: &TestServer, shown: Option<&str>) -> Result<LandingAnswer, ApiError> {
    let arguments =
        json!({ "widths": widths(), "library_id": "7", "media_scope": "series", "shown": shown });
    library(
        api(server, &Stop::default()),
        &KnownItemLimit::default(),
        &LibraryArguments::deserialize(arguments).unwrap(),
    )
}

/// A library of `count` rows that the scope leaves empty; `catalog` answers their refills.
fn server(count: usize, catalog: impl Fn() -> Reply + Send + Sync + 'static) -> TestServer {
    let film = json!({ "content_id": "film", "type": "movie" });
    let rows: Vec<Value> = (0..count)
        .map(|id| json!({ "id": id.to_string(), "items": [film] }))
        .collect();
    TestServer::start(move |request| match request.path() {
        "/api/v2/home/capabilities" => ok(json!({})),
        "/api/v2/catalog" => catalog(),
        _ => ok(json!({ "sections": rows })),
    })
}

fn show(title: &str) -> Reply {
    ok(json!({ "items": [{ "content_id": "show", "type": "series", "title": title }] }))
}

#[test]
fn at_most_three_rows_are_refilled_at_once() {
    let (active, peak) = (AtomicUsize::new(0), Arc::new(AtomicUsize::new(0)));
    let most = peak.clone();
    let server = server(8, move || {
        most.fetch_max(active.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(100));
        active.fetch_sub(1, Ordering::SeqCst);
        show("Show")
    });
    let answer = read(&server, None).unwrap();
    assert_eq!(peak.load(Ordering::SeqCst), REFILLS);
    assert!(!answer.facts.incomplete);
    let rows = answer
        .page
        .unwrap()
        .answer("rows", b"null")
        .unwrap()
        .unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&rows).unwrap();
    let ids: Vec<_> = rows.iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["0", "1", "2", "3", "4", "5", "6", "7"]);
}

#[test]
fn a_rejected_login_starts_no_other_refill() {
    let server = server(12, || Reply::status(401));
    assert!(read(&server, None).is_err_and(|error| error.is_login_rejected()));
    let refills = server.count(|request| request.path() == "/api/v2/catalog");
    assert!(refills <= REFILLS, "{refills}");
}

#[test]
fn the_refilled_titles_are_part_of_the_digest() {
    let title = Arc::new(Mutex::new("One"));
    let current = title.clone();
    let server = server(2, move || show(*current.lock().unwrap()));
    let digest = read(&server, None).unwrap().facts.digest;
    assert!(read(&server, Some(&digest)).unwrap().facts.unchanged);
    *title.lock().unwrap() = "Two";
    assert!(!read(&server, Some(&digest)).unwrap().facts.unchanged);
}
