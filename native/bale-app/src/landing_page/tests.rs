//! The page against a server.

mod focus;
mod heroes;
mod home;
mod menu;
mod opens;
mod reads;

use bale_core::test_http::Reply;
use serde_json::{Value, json};

use super::*;
use crate::test_visit;
use crate::test_visit::landing::{Focus, LandingScreen};

type Visit = test_visit::Visit<LandingPage, LandingScreen, Library>;

/// What the server has.
struct Library {
    /// The rows of the feed; None: they can't be read.
    rows: Option<Vec<Value>>,
    /// What each title's own page adds to its card, by its id. One without an entry can't be read.
    titles: Vec<(&'static str, Value)>,
    /// The answer to a change.
    change: fn() -> Reply,
    /// The answer with the art settings; None: the server has no settings.
    settings: Option<Value>,
}

fn ok(body: Value) -> Reply {
    Reply::ok(body.to_string().into_bytes())
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        let path = target.split('?').next().unwrap_or_default();
        if let Some(id) = path.strip_prefix("/api/v2/catalog/items/") {
            let mut titles = self.titles.iter();
            let title = titles.find(|(known, _)| *known == id);
            return title.map_or(Reply::status(404), |(id, title)| {
                let mut title = title.clone();
                title["content_id"] = json!(id);
                ok(title)
            });
        }
        let rows = |member: &str| match &self.rows {
            Some(rows) => ok(json!({ member: rows })),
            None => Reply::status(500),
        };
        match path {
            "/api/v2/library/7/sections" | "/api/v2/home/sections" => rows("sections"),
            "/api/v2/settings/contract/capabilities" => match &self.settings {
                Some(_) => ok(
                    json!({ "api_version": 1, "manifest_revision": 17, "supports_batched_effective": true }),
                ),
                None => Reply::status(404),
            },
            "/api/v2/settings/values/effective" => ok(self.settings.clone().unwrap()),
            "/api/v2/recommendations/discover" => rows("items"),
            "/api/v2/home/capabilities" => ok(json!({})),
            // What would fill a row again.
            "/api/v2/catalog" => Reply::status(500),
            _ => (self.change)(),
        }
    }
}

fn film(id: &str) -> Value {
    json!({ "content_id": id, "type": "movie", "title": format!("Title {id}"), "year": 2024 })
}

/// An episode that was started, of a series.
fn started(id: &str, series: &str) -> Value {
    json!({
        "content_id": id, "type": "episode", "title": format!("Episode {id}"), "series_id": series,
        "series_title": format!("Series {series}"), "position_seconds": 60, "duration_seconds": 600,
        "progress_updated_at": "2026-10-01T12:00:00Z",
    })
}

/// A row of the server's: its id is also its type and, for a recommendation, its key.
fn row(id: &str, items: Vec<Value>) -> Value {
    json!({ "id": id, "key": id, "title": format!("Row {id}"), "section_type": id, "items": items })
}

/// Two rows of films, the first after a progress row.
fn library() -> Library {
    Library {
        rows: Some(vec![
            row("continue_watching", vec![started("e", "s"), film("a")]),
            row("new", vec![film("a"), film("b"), film("c")]),
            row("top", vec![film("d"), film("b")]),
        ]),
        titles: Vec::new(),
        change: || Reply::status(204),
        settings: None,
    }
}

fn home() -> Feed {
    Feed::Home {
        profile: Some("profile".into()),
    }
}

fn recommended(scope: Option<&str>) -> Feed {
    Feed::Library {
        library_id: "7".into(),
        media_scope: scope.map(str::to_owned),
        title: "Movies".into(),
    }
}

/// What all landings have in common.
fn every_feed() -> [Feed; 3] {
    [home(), recommended(None), Feed::ForYou]
}

/// Those that aren't Home: they are read by one rule.
fn feeds() -> [Feed; 2] {
    [recommended(None), Feed::ForYou]
}

fn visit(feed: Feed, library: Library) -> Visit {
    let mut visit = Visit::of(LandingPage::new(feed), library);
    visit.enter();
    visit
}

impl Visit {
    /// How often the feed was read.
    fn reads(&self) -> usize {
        self.server.count(|request| {
            let path = request.path();
            path.ends_with("/sections") || path.ends_with("/discover")
        })
    }

    /// What the page asked the host for since the last time, without what every opening has.
    fn new_requests(&mut self) -> Vec<Request> {
        let mut asked = std::mem::take(&mut self.asked);
        asked.retain(|request| {
            !matches!(
                request,
                Request::Page { .. } | Request::KeepArtwork { .. } | Request::PrepareAtRest { .. }
            )
        });
        asked
    }
}
