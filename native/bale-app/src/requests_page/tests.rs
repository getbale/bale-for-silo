//! The page against a server.

mod actions;
mod cards;
mod visits;

use bale_core::api::{Api, Stop};
use bale_core::request_calls::{self, ViewerArguments};
use bale_core::test_http::Reply;
use serde_json::{Value, json};

use super::*;
use crate::host::ToastKind;
use crate::test_visit::landing::{Focus, LandingScreen};
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<RequestsPage, LandingScreen, Library>;

const VIEWER: u64 = 3;

/// What the server has.
struct Library {
    /// The viewer's requests; None: they can't be read.
    own: Option<Vec<Value>>,
    /// A shelf each, by its key.
    shelves: Vec<(&'static str, Vec<Value>)>,
    /// What a title's own page adds; None: it can't be read.
    title: Option<Value>,
    /// Of the titles in the library.
    logo: Option<&'static str>,
    /// The answer to a change.
    change: fn() -> Reply,
}

fn ok(body: Value) -> Reply {
    Reply::ok(body.to_string().into_bytes())
}

fn problem(status: u16, kind: &str, detail: &str) -> Reply {
    Reply::Full {
        status,
        headers: Vec::new(),
        body: json!({ "type": kind, "detail": detail })
            .to_string()
            .into_bytes(),
    }
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let path = target.split('?').next().unwrap_or_default();
        if let Some(id) = path.strip_prefix("/api/v2/catalog/items/") {
            let title = json!({
                "content_id": id, "type": "movie", "title": id, "logo_url": self.logo,
            });
            return ok(title);
        }
        match path.strip_prefix("/api/v2/requests/").unwrap_or_default() {
            "status" => ok(json!({
                "requests_enabled": true, "allowed": true, "state": "available",
                "follow_supported": true, "remove_failed_supported": true,
            })),
            "mine" => self.own.as_ref().map_or(Reply::status(500), |own| {
                ok(json!({ "items": own, "page": { "has_more": false } }))
            }),
            "discover" => {
                let sections = self.shelves.iter().map(|(key, results)| {
                    json!({ "key": key, "title": format!("Shelf {key}"), "results": results })
                });
                let rows = self
                    .shelves
                    .iter()
                    .map(|(key, _)| json!({ "key": key, "type": "tmdb" }));
                ok(json!({
                    "items": sections.collect::<Vec<_>>(), "row_order": rows.collect::<Vec<_>>(),
                }))
            }
            title if title.starts_with("detail/") => {
                let mut parts = title.split('/').skip(1);
                let kind = parts.next().unwrap();
                let id: i64 = parts.next().unwrap().parse().unwrap();
                self.title.clone().map_or(Reply::status(500), |mut title| {
                    title["media_type"] = json!(kind);
                    title["tmdb_id"] = json!(id);
                    ok(title)
                })
            }
            // A cancellation, or a request that goes.
            _ => (self.change)(),
        }
    }
}

/// A request of the viewer's own.
fn own(id: &str, state: &str, outcome: &str) -> Value {
    json!({
        "id": id, "media_type": "movie", "tmdb_id": 7, "title": format!("Own {id}"), "state": state,
        "status": state, "outcome": outcome, "created_at": "2026-01-01T00:00:00Z",
        "last_error": if state == "failed" { json!("not_found") } else { Value::Null },
    })
}

/// One that waits, and comes before the others.
fn newer(id: &str) -> Value {
    let mut own = own(id, "pending", "active");
    own["created_at"] = json!("2026-01-02T00:00:00Z");
    own
}

/// A movie that can be requested.
fn movie(id: i64) -> Value {
    json!({
        "media_type": "movie", "tmdb_id": id, "title": format!("Movie {id}"), "vote_average": 5.0,
        "poster_path": format!("/{id}.jpg"), "request": { "requestable": true },
    })
}

/// One of the library.
fn here(id: i64, library: &str) -> Value {
    let mut movie = movie(id);
    movie["availability"] = json!("available");
    movie["library_content_id"] = json!(library);
    movie
}

/// Two requests, one that waits and one that failed, and two shelves.
fn library() -> Library {
    Library {
        own: Some(vec![
            own("a", "pending", "active"),
            own("b", "failed", "failed"),
        ]),
        shelves: vec![
            ("new", vec![movie(1), movie(2), here(3, "lib")]),
            ("top", vec![movie(4), movie(5)]),
        ],
        title: Some(json!({
            "title": "Movie", "vote_average": 8.0, "request": { "requestable": true },
        })),
        logo: None,
        change: || ok(own("a", "cancelled", "cancelled")),
    }
}

fn start() -> Start {
    Start {
        viewer: VIEWER,
        is_sample: false,
    }
}

/// The page on screen, and what the shell knows of the server already.
fn visit(library: Library) -> Visit {
    let mut visit = Visit::of(RequestsPage::new(start()), library);
    learn(&visit, VIEWER);
    visit.enter();
    visit
}

fn learn(visit: &Visit, viewer: u64) {
    let stop = Stop::default();
    let api = Api {
        server: &visit.server.base,
        headers: &[],
        stop: &stop,
    };
    request_calls::status(api, &visit.memory.requests, &ViewerArguments { viewer }).unwrap();
}

/// What the page asked the host for since the last time.
fn asked(visit: &mut Visit) -> Vec<Request> {
    std::mem::take(&mut visit.asked)
}

/// The requests to the server since the last time, in an order of their own.
fn sent(visit: &Visit, seen: &mut usize) -> Vec<String> {
    let all = visit.server.requests();
    let new = all[*seen..].iter();
    let mut new: Vec<String> = new
        .map(|request| format!("{} {}", request.method, request.target))
        .collect();
    *seen = all.len();
    new.sort();
    new
}

const READS: [&str; 2] = [
    "GET /api/v2/requests/discover",
    "GET /api/v2/requests/mine?limit=50",
];

fn toast(text: &str, kind: ToastKind) -> Request {
    Request::Toast {
        text: text.to_owned(),
        kind,
    }
}

/// The list has been read `times` in all, the shell's question apart.
fn assert_reads(visit: &Visit, times: usize) {
    let requests = visit.server.requests().into_iter();
    let reads = requests.filter(|request| request.target == "/api/v2/requests/discover");
    assert_eq!(reads.count(), times);
}
