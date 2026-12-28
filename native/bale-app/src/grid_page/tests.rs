//! The grid pages against a server.

mod controls;
mod returns;
mod visits;

use bale_core::test_http::Reply;
use bale_core::title_calls::TitleArguments;
use serde_json::{Value, json};
use ui::grid_content::{self, Letters, More, State};

use super::saved::SavedLists;
use super::step::{Call, Event, Step};
use super::{GridPage, Start};
use crate::host::{Attach, MenuRow, Request, Told};
use crate::page::Page;
use crate::test_visit::grid::{Focus, GridScreen};
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<GridPage, GridScreen, Library>;

/// What the server has, a string a page and a letter a title. None: the page can't be read.
#[derive(Default)]
struct Library {
    pages: Vec<Option<String>>,
    total: Option<i64>,
    favorites: String,
    /// The answer to every read of cards instead.
    refusal: Option<(u16, Value)>,
    facets: Option<Value>,
}

impl Library {
    fn hold(&mut self, pages: &str) {
        self.pages = pages.split('|').map(|page| Some(page.to_owned())).collect();
    }
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, body: &[u8]) -> Reply {
        let full = |status, body: &Value| Reply::Full {
            status,
            headers: Vec::new(),
            body: body.to_string().into_bytes(),
        };
        if target.contains("/filters") {
            return self
                .facets
                .as_ref()
                .map_or(Reply::status(500), |facets| full(200, facets));
        }
        if let Some((status, problem)) = &self.refusal {
            return full(*status, problem);
        }
        if target.contains("/collections") {
            let collections: Vec<_> = self.pages.iter().flatten().collect();
            let shelf = |(order, titles): (usize, &&String)| {
                let cards = titles.chars().map(|id| json!({ "id": id, "title": id }));
                json!({ "name": format!("Shelf {order}"), "sort_order": order, "collections": cards.collect::<Vec<_>>() })
            };
            let groups: Vec<_> = collections.iter().enumerate().map(shelf).collect();
            return full(200, &json!({ "groups": groups }));
        }
        let body: Value = serde_json::from_slice(body).unwrap_or_default();
        let in_target = target
            .split(['?', '&'])
            .find_map(|part| part.strip_prefix("cursor="));
        let cursor = in_target.or(body["cursor"].as_str());
        let number: usize = cursor.map_or(0, |cursor| cursor.parse().unwrap());
        let Some(titles) = &self.pages[number] else {
            return full(500, &json!({ "title": "Down" }));
        };
        let has_more = number + 1 < self.pages.len();
        let next = has_more.then(|| (number + 1).to_string());
        let items = titles.chars().map(|title| {
            json!({ "content_id": title, "type": "movie", "title": title.to_uppercase().to_string(),
                "poster_url": format!("/{title}.jpg"),
                "user_state": { "is_favorite": self.favorites.contains(title) } })
        });
        full(
            200,
            &json!({ "items": items.collect::<Vec<_>>(), "total": self.total,
                "page": { "has_more": has_more, "next_cursor": next } }),
        )
    }
}

fn start(source: Value) -> Start {
    Start {
        source: serde_json::from_value(source).unwrap(),
        viewer: "me".into(),
        filter: None,
        preserve: true,
    }
}

fn movies() -> Value {
    json!({ "kind": "library", "library_id": "7", "title": "Movies", "media_type": "movie" })
}

fn history() -> Value {
    json!({ "kind": "history" })
}

fn favorites() -> Value {
    json!({ "kind": "personal", "list": "favorites" })
}

fn inline_favorites() -> Value {
    json!({ "kind": "personal", "list": "favorites", "inline": true })
}

fn collection() -> Value {
    json!({ "kind": "collection", "id": "12", "title": "Heists", "user_collection": false,
        "library_id": "7", "media_scope": "movie" })
}

fn collections() -> Value {
    json!({ "kind": "collections", "library_id": "7", "title": "Movies", "media_scope": "movie" })
}

fn row() -> Value {
    json!({ "kind": "section", "section_id": "recent", "title": "Recently Added", "library_id": null,
        "media_scope": null, "opens_in": "4" })
}

impl Visit {
    /// The page before it is on screen, and a server with these pages.
    fn new(source: Value, pages: &str) -> Self {
        Self::with(start(source), pages, &mut SavedLists::default())
    }

    fn with(start: Start, pages: &str, saved: &mut SavedLists) -> Self {
        let mut library = Library::default();
        library.hold(pages);
        Self::of(GridPage::new(start, saved), library)
    }

    /// The page on screen for the first time.
    fn open(source: Value, pages: &str) -> Self {
        let mut visit = Self::new(source, pages);
        visit.enter();
        visit
    }

    fn letters(&self) -> Option<Letters> {
        self.screen.header.letters
    }

    /// The reads of cards so far.
    fn reads(&self) -> Vec<String> {
        let mut requests = self.requests();
        requests.retain(|request| !request.contains("/filters"));
        requests
    }

    fn last_read(&self) -> String {
        self.reads().pop().expect("something was read")
    }
}
