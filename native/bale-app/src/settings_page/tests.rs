//! The page against a server.

mod accent;
mod changes;
mod choices;
mod connection;
mod focus;
mod languages;
mod lines;
mod look;
mod on_this_xbox;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use bale_core::session_memory::Memory;
use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::input::Action;

use super::*;
use crate::test_visit::settings::SettingsScreen;
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<SettingsPage, SettingsScreen, Library>;

const DEVICE: &str = "profile_device";
const PROFILE: &str = "profile";

/// The settings the server has, without the `playback.` before their keys.
struct Library {
    values: RefCell<BTreeMap<(String, String), Value>>,
    revision: i64,
    /// Settings that this server doesn't have.
    lacks: Vec<&'static str>,
    refuses_changes: Cell<bool>,
    refuses_reads: Cell<bool>,
}

impl Library {
    fn new() -> Self {
        Self {
            values: RefCell::default(),
            revision: 35,
            lacks: Vec::new(),
            refuses_changes: Cell::new(false),
            refuses_reads: Cell::new(false),
        }
    }

    fn with(self, scope: &str, key: &str, value: impl Into<Value>) -> Self {
        self.set(scope, key, value);
        self
    }

    fn set(&self, scope: &str, key: &str, value: impl Into<Value>) {
        let key = (key.to_owned(), scope.to_owned());
        self.values.borrow_mut().insert(key, value.into());
    }

    fn get(&self, scope: &str, key: &str) -> Option<Value> {
        let key = (key.to_owned(), scope.to_owned());
        self.values.borrow().get(&key).cloned()
    }

    fn effective(&self, target: &str) -> Reply {
        let keys = target.split(['?', '&']).skip(1);
        let keys: Vec<&str> = keys
            .filter_map(|key| key.strip_prefix("keys=playback."))
            .collect();
        if keys.iter().any(|key| self.lacks.contains(key)) {
            return Reply::status(422);
        }
        let row = |key: &&str| {
            let of = |scope: &str| Some((self.get(scope, key)?, scope.to_owned()));
            let (value, scope) = of(DEVICE).or_else(|| of(PROFILE))?;
            Some(json!({ "key": format!("playback.{key}"), "value": value, "scope": scope }))
        };
        let items: Vec<Value> = keys.iter().filter_map(row).collect();
        ok(&json!({ "items": items, "revision": self.revision }))
    }
}

fn ok(body: &Value) -> Reply {
    Reply::ok(body.to_string().into_bytes())
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, body: &[u8]) -> Reply {
        if target.contains("/film") {
            return ok(&json!({ "content_id": "film", "type": "movie", "title": "Film" }));
        }
        let is_refused = |refuses: &Cell<bool>| refuses.get().then(|| Reply::status(500));
        let Some((key, scope)) = target
            .strip_prefix("/api/v2/settings/values/playback.")
            .and_then(|rest| rest.split_once("?scope="))
        else {
            assert!(target.contains("/effective?"), "{target}");
            return is_refused(&self.refuses_reads).unwrap_or_else(|| self.effective(target));
        };
        if let Some(refused) = is_refused(&self.refuses_changes) {
            return refused;
        }
        match body {
            [] => {
                let key = (key.to_owned(), scope.to_owned());
                self.values.borrow_mut().remove(&key);
            }
            body => {
                let body: Value = serde_json::from_slice(body).unwrap();
                self.set(scope, key, body["value"].clone());
            }
        }
        Reply::status(204)
    }
}

/// What the page gets of this Xbox.
fn xbox() -> OnThisXbox {
    let xbox = json!({
        "app_version": "1.2.3", "opens_last_profile": true,
        "hardware_decoding": "on", "sdr_white_nits": 100, "uses_xbox_captions": false, "xbox_captions": null,
        "buffering_quality_mode": null, "accent": null, "server_accent": "#E3B54B",
        "connection": { "state": null, "offered": false, "metered": false, "is_testing": false }
    });
    OnThisXbox {
        server_name: "Living room".into(),
        server_address: "https://silo.example/".into(),
        profile_name: Some("Test".into()),
        saved_username: Some("tester".into()),
        ..serde_json::from_value(xbox).unwrap()
    }
}

/// The page before it is on screen.
fn page_of(library: Library) -> Visit {
    let memory = Memory::default();
    let page = SettingsPage::new(memory.settings.clone());
    let mut visit = Visit::of(page, library);
    visit.memory = memory;
    visit
}

fn enter(visit: &mut Visit, xbox: OnThisXbox) {
    visit.enter_as(Attach {
        on_this_xbox: Some(xbox),
        ..attach()
    });
}

fn open(library: Library) -> Visit {
    open_with(library, xbox())
}

fn open_with(library: Library, xbox: OnThisXbox) -> Visit {
    let mut visit = page_of(library);
    enter(&mut visit, xbox);
    visit
}

/// The value of a row.
fn value<'a>(visit: &'a Visit, category: &str, row: &str) -> &'a str {
    &visit.screen.row(category, row).value
}

/// The bodies and addresses of the changes, after those of the reads.
fn changes(visit: &Visit) -> Vec<String> {
    let requests = visit.server.requests().into_iter();
    let changes = requests.filter(|request| request.method != "GET");
    let text = changes.map(|request| {
        let start = "/api/v2/settings/values/playback.";
        let target = request.target.strip_prefix(start).unwrap();
        let (key, scope) = target.split_once("?scope=").unwrap();
        let body = String::from_utf8(request.body).unwrap();
        let text = format!("{} {key} {scope} {body}", request.method);
        text.trim_end().to_owned()
    });
    text.collect()
}

fn reads(visit: &Visit) -> usize {
    visit.server.count(|request| request.method == "GET")
}

#[test]
fn it_shows_what_is_known_and_reads_everything_again() {
    let mut visit = page_of(Library::new().with(PROFILE, "auto_play_next", false));
    visit.is_slow = true;
    enter(&mut visit, xbox());
    assert_eq!(visit.screen.content.title, "Settings");
    let categories = visit.screen.content.categories.iter();
    let categories: Vec<&str> = categories.map(|category| category.label.as_str()).collect();
    assert_eq!(
        categories,
        [
            "Account",
            "Playback",
            "Audio",
            "Subtitles",
            "Appearance",
            "About"
        ]
    );
    assert_eq!(visit.on(), "Account");
    assert_eq!(
        visit.asked,
        [
            Request::Page {
                title: "Settings".to_owned()
            },
            Request::ReadAccount,
            Request::ReadConnection
        ]
    );
    let viewer = 0;
    assert_eq!(
        visit.waiting,
        [Call::Playback { viewer }, Call::Subtitles { viewer }]
    );
    let next_episode = |visit: &Visit| value(visit, "Playback", "Next episode").to_owned();
    assert_eq!(next_episode(&visit), "Profile setting · Auto-play");
    visit.answer();
    assert_eq!(next_episode(&visit), "Profile setting · Ask");
    visit.answer();
    assert_eq!(visit.screen.moves, 0);
}

#[test]
fn a_failed_read_leaves_what_is_known() {
    let library = Library::new();
    library.refuses_reads.set(true);
    let visit = open(library);
    assert_eq!(reads(&visit), 2);
    assert!(visit.screen.results("Audio").is_empty());
    assert_eq!(value(&visit, "Subtitles", "When to show subtitles"), "Auto");
}

#[test]
fn a_viewer_who_left_gets_nothing_on_screen() {
    let mut visit = page_of(Library::new());
    visit.enter_as(Attach {
        current: false,
        ..attach()
    });
    assert_eq!(visit.screen.drawings, 0);
    assert_eq!(visit.asked.len(), 1);
    assert_eq!(reads(&visit), 0);

    let mut visit = page_of(Library::new());
    visit.is_slow = true;
    enter(&mut visit, xbox());
    let drawings = visit.screen.drawings;
    visit.memory.settings.forget();
    visit.answer();
    visit.told(Told::Account {
        username: Some("another".to_owned()),
    });
    assert_eq!(visit.screen.drawings, drawings);
    assert_eq!(reads(&visit), 0);
}

#[test]
fn the_debug_server_sees_where_focus_is() {
    let mut visit = open(Library::new());
    assert_eq!(
        visit.page.describe(),
        "settings category=Account focus=category open=none"
    );
    visit.select("Playback", "Skip intros");
    assert_eq!(
        visit.page.describe(),
        "settings category=Playback focus=Skip intros open=choices"
    );
}
