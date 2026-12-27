//! A library's rows and their refills. The samples were compared with the C# this replaced when they were made.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

use super::super::tests::{api, ok, widths};
use super::*;
use crate::api::Stop;
use crate::catalog::rows::Row;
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

// ---- What a row is filled with

const SHORT: &str = r#"{"id":"recent","item_limit":20,"total_count":100,"items":[
    {"content_id":"show","type":"series"},{"content_id":"show","type":"series"}]}"#;

/// The library's rows, read in this scope. `catalog` answers a refill by its row and its cursor.
struct Read {
    server: TestServer,
    answer: Result<LandingAnswer, ApiError>,
}

impl Read {
    fn new(
        sections: &str,
        scope: Option<&str>,
        catalog: impl Fn(&str, Option<&str>) -> Reply + Send + Sync + 'static,
    ) -> Self {
        let sections = format!(r#"{{"sections":[{sections}]}}"#);
        let server = TestServer::start(move |request| match request.path() {
            "/api/v2/home/capabilities" => ok(json!({})),
            "/api/v2/catalog" => {
                let query = Query::of(&request.target);
                catalog(
                    &query.get("section_id").unwrap(),
                    query.get("cursor").as_deref(),
                )
            }
            _ => Reply::ok(sections.clone().into_bytes()),
        });
        let arguments = json!({ "widths": widths(), "library_id": "7", "media_scope": scope });
        let answer = library(
            api(&server, &Stop::default()),
            &KnownItemLimit::default(),
            &LibraryArguments::deserialize(arguments).unwrap(),
        );
        Self { server, answer }
    }

    /// Read without a refill.
    fn alone(sections: &str, scope: Option<&str>) -> Self {
        Self::new(sections, scope, |_, _| panic!("no row is refilled"))
    }

    fn rows(&self) -> &[Row] {
        &self.answer.as_ref().unwrap().page.as_ref().unwrap().rows
    }

    fn ids(&self, row: usize) -> Vec<&str> {
        let cards = self.rows()[row].cards.iter();
        cards.map(|card| &*card.content_id).collect()
    }

    fn is_incomplete(&self) -> bool {
        self.answer.as_ref().unwrap().facts.incomplete
    }

    fn pages(&self) -> usize {
        self.server
            .count(|request| request.path() == "/api/v2/catalog")
    }
}

/// The parameters of a request.
struct Query(Vec<(String, String)>);

impl Query {
    fn of(target: &str) -> Self {
        let query = target.split_once('?').map_or("", |(_, query)| query);
        let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
        Self(
            pairs
                .map(|(name, value)| (name.to_owned(), decoded(value)))
                .collect(),
        )
    }

    fn get(&self, name: &str) -> Option<String> {
        let found = self.0.iter().find(|(key, _)| key == name)?;
        Some(found.1.clone())
    }
}

fn decoded(value: &str) -> String {
    let mut parts = value.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        let (code, rest) = part.split_at(2);
        bytes.push(u8::from_str_radix(code, 16).unwrap());
        bytes.extend(rest.as_bytes());
    }
    String::from_utf8(bytes).unwrap()
}

fn body(text: &str) -> Reply {
    Reply::ok(text.as_bytes().to_vec())
}

#[test]
fn a_series_row_is_refilled_past_films() {
    let recent = r#"{"id":"recent","title":"Recent","item_limit":1,"total_count":1,"items":[{"content_id":"film","type":"movie"}]}"#;
    let read = Read::new(recent, Some("series"), |_, cursor| match cursor {
        None => body(
            r#"{"items":[{"content_id":"film","type":"movie"}],"page":{"has_more":true,"next_cursor":"opaque +/=?&é"}}"#,
        ),
        Some("opaque +/=?&é") => {
            body(r#"{"items":[{"content_id":"show","type":"series"}],"page":{"has_more":false}}"#)
        }
        Some(_) => Reply::status(400),
    });
    assert_eq!(read.ids(0), ["show"]);
    let row = read.rows()[0].facts();
    assert_eq!(
        (&row["library_id"], &row["media_scope"], &row["explore_all"]),
        (&json!("7"), &json!("series"), &json!(true))
    );
    assert!(!read.is_incomplete());
    assert_eq!(read.pages(), 2);
}

#[test]
fn the_titles_a_row_came_with_lead_and_keep_their_progress() {
    let watching = r#"{"id":"continue","section_type":"continue_watching","item_limit":2,"total_count":3,"items":[
        {"content_id":"episode","type":"episode","series_id":"show","series_title":"Show","position_seconds":73,
         "duration_seconds":1200,"item_source":"continue_watching"}]}"#;
    let read = Read::new(watching, Some("series"), |_, _| {
        body(
            r#"{"items":[{"content_id":"other","type":"episode","series_id":"other-show","position_seconds":42,
            "duration_seconds":900,"item_source":"continue_watching"},{"content_id":"episode","type":"episode","position_seconds":1},
            {"content_id":"other","type":"episode"}],"page":{"has_more":true,"next_cursor":"unneeded"}}"#,
        )
    });
    assert_eq!(read.ids(0), ["episode", "other"]);
    let positions = [0, 1].map(|card| read.rows()[0].cards[card].position_seconds);
    assert_eq!(positions, [Some(73.0), Some(42.0)]);
    assert!(read.rows()[0].wide);
}

#[test]
fn a_profiles_own_row_is_not_refilled() {
    for flag in ["customized", "is_custom"] {
        let mine = format!(
            r#"{{"id":"mine","item_limit":2,"total_count":21,"{flag}":true,"items":[
            {{"content_id":"show","type":"series"}},{{"content_id":"film","type":"movie"}}]}}"#
        );
        let read = Read::alone(&mine, Some("series"));
        assert_eq!(read.ids(0), ["show"]);
        assert!(read.is_incomplete());
    }
}

#[test]
fn a_full_or_exhausted_row_is_not_refilled() {
    for (scope, limit, total, count, rows) in [
        (None, 1, 20, 20, 1),
        (Some("movie"), 1, 20, 20, 1),
        (Some("movie"), 30, 40, 40, 1),
        (Some("series"), 20, 1, 1, 0),
    ] {
        let items: Vec<Value> = (1..=count)
            .map(|id| json!({ "content_id": id.to_string(), "type": "movie" }))
            .collect();
        let recent =
            json!({ "id": "recent", "item_limit": limit, "total_count": total, "items": items });
        let read = Read::alone(&recent.to_string(), scope);
        assert_eq!(read.rows().len(), rows, "{scope:?}, {limit}");
        assert!(!read.is_incomplete());
    }
}

#[test]
fn a_refill_ends_after_eight_pages() {
    let recent = r#"{"id":"recent","item_limit":1,"items":[{"content_id":"film","type":"movie"}]}"#;
    let read = Read::new(recent, Some("series"), |_, cursor| {
        let next = cursor.map_or(0, |cursor| cursor.parse::<i32>().unwrap()) + 1;
        ok(json!({
            "items": [{ "content_id": format!("film-{next}"), "type": "movie" }],
            "page": { "has_more": true, "next_cursor": next.to_string() },
        }))
    });
    assert!(read.rows().is_empty() && read.is_incomplete());
    assert_eq!(read.pages(), PAGES);
}

#[test]
fn an_odd_catalog_page_ends_the_refill() {
    let show = r#"{"items":[{"content_id":"show","type":"series"}]"#;
    for (page, cards, is_incomplete) in [
        (format!(r#"{show},"page":{{"has_more":true}}}}"#), 1, true),
        (format!(r#"{show},"page":{{"has_more":true,"next_cursor":" "}}}}"#), 1, true),
        (format!(r#"{show},"page":{{"has_more":true,"next_cursor":"again"}}}}"#), 1, true),
        (r#"{"items":[],"page":{"has_more":true,"next_cursor":"next"}}"#.to_owned(), 0, true),
        (format!("{show}}}"), 1, false),
        (
            r#"{"items":[{"type":"series"},{"type":"series"},{"content_id":"show","type":" Shows "}]}"#.to_owned(),
            2,
            false,
        ),
        ("{}".to_owned(), 0, false),
        ("null".to_owned(), 0, false),
        (String::new(), 0, true),
        ("<html>".to_owned(), 0, true),
    ] {
        let recent = r#"{"id":"recent","item_limit":20,"total_count":100,"items":[]}"#;
        let sent = page.clone();
        let read = Read::new(recent, Some("series"), move |_, _| body(&sent));
        let found: usize = read.rows().iter().map(|row| row.cards.len()).sum();
        assert_eq!((found, read.is_incomplete()), (cards, is_incomplete), "{page}");
    }
}

#[test]
fn a_failed_refill_keeps_the_row_and_a_rejected_login_does_not() {
    for status in [500, 404] {
        let read = Read::new(SHORT, Some("series"), move |_, _| Reply::status(status));
        assert_eq!(read.ids(0), ["show"]);
        assert!(read.is_incomplete());
    }
    let read = Read::new(SHORT, Some("series"), |_, _| Reply::status(401));
    assert!(read.answer.is_err_and(|error| error.is_login_rejected()));
}

#[test]
fn refilled_rows_keep_the_servers_order_without_the_featured_one() {
    let sections: Vec<String> = (0..7)
        .map(|id| {
            let film = json!({ "content_id": "film", "type": "movie" });
            let section = json!({
                "id": id.to_string(), "featured": id == 6, "item_limit": 1, "total_count": 1, "items": [film],
            });
            section.to_string()
        })
        .collect();
    let read = Read::new(
        &sections.join(","),
        Some("series"),
        |id, cursor| match cursor {
            None => body(
                r#"{"items":[{"content_id":"film","type":"movie"}],"page":{"has_more":true,"next_cursor":"next"}}"#,
            ),
            Some(_) => ok(json!({
                "items": [{ "content_id": format!("show-{id}"), "type": "series" }], "page": { "has_more": false },
            })),
        },
    );
    let rows = read.rows().iter().enumerate();
    let rows: Vec<_> = rows
        .map(|(row, shown)| (shown.id.clone(), read.ids(row).join(",")))
        .collect();
    let expected: Vec<_> = (0..6)
        .map(|id| (id.to_string(), format!("show-{id}")))
        .collect();
    assert_eq!(rows, expected);
    assert!(!read.is_incomplete());
}

#[test]
fn the_scope_applies_to_the_cards_and_to_explore_all() {
    let sections = r#"
        {"id":"hero","featured":true,"items":[{"content_id":"h","type":"movie"}]},
        {"id":"mixed","title":"Mixed","section_type":"continue_watching","total_count":4,"item_limit":20,"items":[
            {"content_id":"m","type":"movie"},{"content_id":"s","type":"series"},{"content_id":"e","type":"episode"},
            {"content_id":"b","type":"ebook"}]},
        {"id":"books","items":[{"content_id":"b2","type":"ebook"}]}"#;
    for (scope, cards) in [
        (None, &["m", "s", "e"][..]),
        (Some("movie"), &["m"]),
        (Some("series"), &["s", "e"]),
    ] {
        let read = Read::new(sections, scope, |_, _| body("{}"));
        let [row] = read.rows() else {
            panic!("{} rows", read.rows().len());
        };
        let facts = row.facts();
        assert_eq!(
            (&facts["id"], &facts["media_scope"], &facts["library_id"]),
            (&json!("mixed"), &json!(scope), &json!("7"))
        );
        assert_eq!(read.ids(0), cards);
    }
}

#[test]
fn a_librarys_row_of_collections_keeps_every_card() {
    let collections = r#"{"id":"picks","title":"Our Picks","section_type":"collection_posters","featured":true,"total_count":5,
        "items":[],"collections":[
        {"id":"10","source":"library","title":"Heists","item_count":3,"library_id":"1","poster_url":"/p/10.jpg"},
        {"id":"11","source":"library","title":"Reading","item_count":1,"library_id":"9","poster_url":"/p/11.jpg"},
        {"id":"10","source":"user","title":"Mine","item_count":0,"creator_profile_id":"me"},
        {"id":"12","source":"user","title":"Shared","item_count":1200,"creator_profile_id":"other"},
        {"id":"13","source":"library","title":"No library"},{"id":"","source":"user","title":"Blank"},
        {"id":"10","source":"library","title":"Duplicate","library_id":"1"}]}"#;
    let ids =
        ["library:10", "library:11", "user:10", "user:12"].map(|id| format!("collection:{id}"));
    for scope in [None, Some("movie")] {
        let read = Read::alone(collections, scope);
        assert_eq!(read.ids(0), ids);
        assert!(!read.rows()[0].offers_explore_all() && !read.is_incomplete());
    }
}

#[test]
fn a_scope_is_part_of_the_digest() {
    let read = |server: &TestServer, scope: Option<&str>, shown: Option<&str>| {
        let arguments =
            json!({ "widths": widths(), "library_id": "7", "media_scope": scope, "shown": shown });
        let arguments = LibraryArguments::deserialize(arguments).unwrap();
        let answer = library(
            api(server, &Stop::default()),
            &KnownItemLimit::default(),
            &arguments,
        );
        answer.unwrap().facts
    };
    let server = server(1, || show("Show"));
    let digest = read(&server, Some("series"), None).digest;
    assert!(read(&server, Some("series"), Some(&digest)).unchanged);
    assert!(!read(&server, None, Some(&digest)).unchanged);
    // Home alone needs the art settings.
    assert_eq!(
        server.count(|request| request.path().starts_with("/api/v2/settings/")),
        0
    );
}

#[test]
fn a_library_asks_for_the_advertised_row_cap() {
    for (capabilities, limit) in [
        (json!({}), None),
        (json!({ "section_item_limit_max": 10 }), Some("10")),
        (json!({ "section_item_limit_max": 100 }), Some("20")),
    ] {
        let server = TestServer::start(move |request| match request.path() {
            "/api/v2/home/capabilities" => ok(capabilities.clone()),
            _ => ok(json!({ "sections": [] })),
        });
        read(&server, None).unwrap();
        let requests = server.requests();
        let asked = requests
            .iter()
            .find(|request| request.path().ends_with("/sections"));
        let asked = Query::of(&asked.unwrap().target).get("item_limit");
        assert_eq!(asked.as_deref(), limit);
    }
}

#[test]
fn a_refused_library_keeps_the_servers_words() {
    let server = TestServer::start(|request| {
        match request.path() {
        "/api/v2/home/capabilities" => ok(json!({})),
        _ => Reply::Full {
            status: 404,
            headers: vec![("Content-Type".into(), "application/problem+json".into())],
            body: br#"{"type":"x/not_found","title":"Not found","detail":"No such library","status":404}"#.to_vec(),
        },
    }
    });
    let Err(ApiError::Refused(refusal)) = read(&server, None) else {
        panic!("it was refused");
    };
    assert_eq!(
        (refusal.status, refusal.problem.detail.as_deref()),
        (404, Some("No such library"))
    );
}

#[test]
fn a_stopped_read_starts_no_other_refill() {
    let stop = Arc::new(Stop::default());
    let stopper = stop.clone();
    let server = server(8, move || {
        stopper.stop();
        show("Show")
    });
    let arguments = json!({ "widths": widths(), "library_id": "7", "media_scope": "series" });
    let arguments = LibraryArguments::deserialize(arguments).unwrap();
    let answer = library(api(&server, &stop), &KnownItemLimit::default(), &arguments);
    assert!(matches!(answer, Err(ApiError::Stopped)));
    let refills = server.count(|request| request.path() == "/api/v2/catalog");
    assert!(refills <= REFILLS, "{refills}");
}

#[test]
fn the_samples_have_the_same_rows() {
    #[derive(Deserialize)]
    struct Sample {
        sections: String,
        scope: Option<String>,
        incomplete: bool,
        /// Each row's id, whether it ends in Explore all, and its cards.
        rows: Vec<(String, bool, Vec<String>)>,
    }
    // Any row's refill gets a page of titles with their own ids and mixed types.
    let page = r#"{"items":[{"content_id":"r1","type":"movie"},{"content_id":"r2","type":"series"},
        {"content_id":"r3","type":"episode","item_source":"in_progress"},{"content_id":"r4","type":"book"}]}"#;
    let samples = include_str!("../../../tests/fixtures/library-landings.json");
    let samples: Vec<Sample> = serde_json::from_str(samples).unwrap();
    assert!(samples.len() > 10);
    for (number, sample) in samples.into_iter().enumerate() {
        let sections = sample.sections.trim();
        let sections = sections.strip_prefix(r#"{"sections":["#).unwrap();
        let sections = sections.strip_suffix("]}").unwrap();
        let read = Read::new(sections, sample.scope.as_deref(), move |_, _| body(page));
        let rows = read.rows().iter().map(|row| {
            let cards = row.cards.iter().map(|card| card.content_id.clone());
            (row.id.clone(), row.offers_explore_all(), cards.collect())
        });
        assert_eq!(rows.collect::<Vec<_>>(), sample.rows, "{number}");
        assert_eq!(read.is_incomplete(), sample.incomplete, "{number}");
    }
}
