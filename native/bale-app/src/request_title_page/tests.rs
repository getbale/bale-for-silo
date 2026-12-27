//! The page against a server.

mod buttons;
mod opens;
mod presses;
mod visits;

use bale_core::api::{Api, Stop};
use bale_core::http_request::Failure;
use bale_core::request_calls::{self, ViewerArguments};
use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::input::Action;

use super::*;
use crate::host::ToastKind;
use crate::test_visit::detail::DetailScreen;
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<RequestTitlePage, DetailScreen, Library>;

const VIEWER: u64 = 3;
const TITLE: &str = "GET /api/v2/requests/detail/movie/7";
const OWN: &str = "GET /api/v2/requests/mine?limit=50";

/// What the server has.
struct Library {
    /// The title; None: it can't be read.
    title: Option<Value>,
    /// The viewer's requests.
    own: Vec<Value>,
    enabled: bool,
    /// The answer to a change.
    change: Box<dyn Fn() -> Reply + Send>,
}

fn ok(body: Value) -> Reply {
    Reply::ok(body.to_string().into_bytes())
}

fn problem(status: u16, detail: &str) -> Reply {
    Reply::Full {
        status,
        headers: Vec::new(),
        body: json!({ "type": "quota", "detail": detail })
            .to_string()
            .into_bytes(),
    }
}

/// An answer nobody can read: the server may have made the change.
fn garbled() -> Reply {
    Reply::ok(b"{".to_vec())
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let path = target.split('?').next().unwrap_or_default();
        match path {
            "/api/v2/requests/status" => ok(json!({
                "requests_enabled": self.enabled, "allowed": true, "state": "available",
                "follow_supported": true, "remove_failed_supported": true,
            })),
            "/api/v2/requests/mine" => {
                ok(json!({ "items": self.own, "page": { "has_more": false } }))
            }
            _ if path.starts_with("/api/v2/requests/detail/") => {
                self.title.clone().map_or(Reply::status(500), ok)
            }
            _ => (self.change)(),
        }
    }
}

/// The viewer's request for the title.
fn own(state: &str) -> Value {
    let outcome = match state {
        "failed" | "declined" | "cancelled" => state,
        _ => "active",
    };
    json!({
        "id": "r1", "media_type": "movie", "tmdb_id": 7, "title": "Harbor", "state": state,
        "status": state, "outcome": outcome, "created_at": "2026-01-02T03:04:05Z",
    })
}

/// A movie that can be requested, and two more like it, the first of which the library has.
fn harbor() -> Value {
    json!({
        "media_type": "movie", "tmdb_id": 7, "title": "Harbor", "year": 2024, "runtime": 118,
        "overview": "A harbor.", "backdrop_path": "/b.jpg", "genres": ["Drama"],
        "vote_average": 7.0, "director": "D. Rector", "request": { "requestable": true },
        "recommendations": [
            { "media_type": "movie", "tmdb_id": 8, "title": "Lantern", "poster_path": "/l.jpg",
              "availability": "available", "library_content_id": "m8" },
            { "media_type": "series", "tmdb_id": 10, "title": "Mill",
              "request": { "requestable": true } },
        ],
    })
}

/// It, of which the server says this.
fn stands(request: Value) -> Library {
    let mut library = library();
    library.title.as_mut().unwrap()["request"] = request;
    library
}

fn library() -> Library {
    Library {
        title: Some(harbor()),
        own: Vec::new(),
        enabled: true,
        change: Box::new(|| Reply::status(500)),
    }
}

/// One with a request of the viewer's own.
fn requested(state: &str) -> Library {
    Library {
        own: vec![own(state)],
        ..library()
    }
}

/// One with a title another member has requested.
fn theirs(following: bool) -> Library {
    stands(json!({
        "state": "pending", "reason": "already_requested", "following": following,
    }))
}

fn start() -> Start {
    Start {
        viewer: VIEWER,
        media_type: "movie".to_owned(),
        tmdb_id: 7,
    }
}

/// The page before it is on screen, and what the shell knows of the server already.
fn before(library: Library) -> Visit {
    let visit = Visit::of(RequestTitlePage::new(start()), library);
    learn(&visit, VIEWER);
    visit
}

fn visit(library: Library) -> Visit {
    let mut visit = before(library);
    visit.enter();
    give_day(&mut visit);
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

/// The host answers, when the page asked it for a day.
fn give_day(visit: &mut Visit) {
    let is_day = |request: &Request| matches!(request, Request::Day { .. });
    let Some(at) = visit.asked.iter().position(is_day) else {
        return;
    };
    let Request::Day { time } = visit.asked.remove(at) else {
        unreachable!()
    };
    let day = Some("Jan 2".to_owned());
    visit.told(Told::Day { time, day });
}

/// What the page asked the host for since the last time.
fn asked(visit: &mut Visit) -> Vec<Request> {
    std::mem::take(&mut visit.asked)
}

fn toast(text: &str, kind: ToastKind) -> Request {
    Request::Toast {
        text: text.to_owned(),
        kind,
    }
}

/// The changes the server was asked for.
fn changes(visit: &Visit) -> Vec<String> {
    let requests = visit.server.requests().into_iter();
    let changes = requests.filter(|request| request.method != "GET");
    changes
        .map(|request| format!("{} {}", request.method, request.target))
        .collect()
}

/// How often the title was read.
fn reads(visit: &Visit) -> usize {
    let is_read = |line: &&String| *line == TITLE;
    let requests = visit.server.requests().into_iter();
    let lines: Vec<_> = requests
        .map(|request| format!("{} {}", request.method, request.target))
        .collect();
    lines.iter().filter(is_read).count()
}

fn alert(visit: &Visit) -> &str {
    &visit.screen.content.hero.alert
}
