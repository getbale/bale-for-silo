//! The page against a server, with a stand-in for the drawn page that holds what is on screen.

mod controls;
mod returns;
mod visits;

use std::sync::{Arc, Mutex, MutexGuard};

use bale_core::api::{Api, Stop};
use bale_core::grid_calls;
use bale_core::test_http::{Reply, TestServer};
use serde_json::{Value, json};
use ui::grid_content::{self, Header, Item, Letters, More, State};

use super::saved::SavedLists;
use super::step::{Attach, Draw, Event, Request, Step, Told};
use super::{GridPage, Start, menu};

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

/// What has focus on the drawn page.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    Nothing,
    Card(usize),
    Pill(usize),
    Button,
}

struct Screen {
    items: Vec<Item>,
    header: Header,
    state: State,
    action: Option<&'static str>,
    more: More,
    focus: Focus,
    /// The line the card with focus was put on.
    line: usize,
    /// How often the cards were replaced.
    drawings: usize,
}

struct Visit {
    page: GridPage,
    server: TestServer,
    library: Arc<Mutex<Library>>,
    screen: Screen,
    /// What the page asked the host for, without the names for the screen reader.
    asked: Vec<Request>,
    /// Reads the server has not answered yet: only with `is_slow`.
    waiting: Vec<Step>,
    is_slow: bool,
    rest: Option<u64>,
}

fn attach() -> Attach {
    serde_json::from_value(json!({ "current": true, "badges": null, "ratings": ["imdb"] })).unwrap()
}

/// The .NET tests hold the host to the same samples (AppPageTests).
#[test]
fn what_the_host_says_is_understood() {
    let samples = include_str!("../../tests/data/grid-told.json");
    let samples: [Value; 6] = serde_json::from_str(samples).unwrap();
    let [attach, library, history, flags, restore, back] = samples;
    let attach: Attach = serde_json::from_value(attach).unwrap();
    assert!(attach.current && attach.look.badges.is_none());
    assert_eq!(attach.look.ratings, ["imdb", "rt_critic"]);
    assert_eq!(attach.thousands.count(12_345_678), "1,23,45,678");
    let library: Start = serde_json::from_value(library).unwrap();
    assert_eq!(
        (library.viewer.as_str(), library.preserve),
        ("profile", true)
    );
    assert_eq!(library.filter.as_deref(), Some(r#"{"sort":"title"}"#));
    let history: Start = serde_json::from_value(history).unwrap();
    assert_eq!((history.viewer.as_str(), history.preserve), ("", false));
    assert_eq!(history.filter, None);
    let Told::Flags(flags) = serde_json::from_value(flags).unwrap() else {
        panic!("not flags");
    };
    assert_eq!(flags.content_id, "title");
    assert!(flags.in_watchlist && !flags.favorite && flags.played && !flags.clear_progress);
    let Told::Restore(restore) = serde_json::from_value(restore).unwrap() else {
        panic!("not a restore");
    };
    assert_eq!(restore.content_id, "title");
    assert!(matches!(
        serde_json::from_value(back).unwrap(),
        Told::MenuBack
    ));
}

fn start(source: Value) -> Start {
    serde_json::from_value(json!({ "source": source, "viewer": "me", "preserve": true })).unwrap()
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
        let library = Arc::new(Mutex::new(Library::default()));
        library.lock().unwrap().hold(pages);
        let answers = Arc::clone(&library);
        let server = TestServer::start(move |request| {
            answers
                .lock()
                .unwrap()
                .answer(&request.target, &request.body)
        });
        Self {
            page: GridPage::new(start, saved),
            server,
            library,
            screen: Screen::new(),
            asked: Vec::new(),
            waiting: Vec::new(),
            is_slow: false,
            rest: None,
        }
    }

    /// The page on screen for the first time.
    fn open(source: Value, pages: &str) -> Self {
        let mut visit = Self::new(source, pages);
        visit.enter();
        visit
    }

    fn library(&self) -> MutexGuard<'_, Library> {
        self.library.lock().unwrap()
    }

    fn enter(&mut self) {
        self.screen = Screen::new();
        self.step(Event::HostFocus(true));
        self.step(Event::Open {
            attach: attach(),
            scale: 2.0,
        });
    }

    /// Off the screen, and back once whatever was changed meanwhile is saved.
    fn come_back(&mut self) {
        self.step(Event::Close);
        self.enter();
        self.settle();
    }

    /// The flags that were set on a title's page are saved.
    fn settle(&mut self) {
        let ticket = self.asked.iter().rev().find_map(|request| match request {
            Request::WaitForWrites { ticket } => Some(*ticket),
            _ => None,
        });
        if let Some(ticket) = ticket {
            self.step(Event::Told(Told::WritesSettled { ticket }));
        }
    }

    fn step(&mut self, event: Event) {
        let before = self.screen.focus;
        let steps = self.page.step(event);
        self.carry_out(steps);
        // The drawn page posts its events: they come after everything the page did in that step.
        if self.screen.focus != before {
            self.tell_focus();
        }
    }

    fn carry_out(&mut self, steps: Vec<Step>) {
        for step in steps {
            match step {
                Step::Draw(draw) => self.screen.draw(draw),
                Step::Ask(Request::Names { names, append }) => {
                    let shown = self.screen.items.iter().map(|item| &item.name);
                    let shown: Vec<_> = shown.collect();
                    assert!(append || names.len() == shown.len());
                    assert_eq!(
                        shown[shown.len() - names.len()..],
                        names.iter().collect::<Vec<_>>()
                    );
                }
                Step::Ask(Request::Focused { .. }) => {}
                Step::Ask(request) => self.asked.push(request),
                Step::Rest { ticket } => self.rest = Some(ticket),
                Step::Pictures(_) => {}
                step @ (Step::Read { .. } | Step::ReadFacets { .. }) => {
                    self.waiting.push(step);
                    if !self.is_slow {
                        self.answer();
                    }
                }
            }
        }
    }

    /// The server answers what it was asked first.
    fn answer(&mut self) {
        let stop = Stop::default();
        let api = Api {
            server: &self.server.base,
            headers: &[],
            stop: &stop,
        };
        let event = match self.waiting.remove(0) {
            Step::Read { serial, cards, ask } => Event::Read {
                serial,
                generation: ask.generation,
                answer: grid_calls::read(api, &cards, &ask),
            },
            Step::ReadFacets { ticket, arguments } => Event::Facets {
                ticket,
                facets: grid_calls::facets(api, &arguments).ok(),
            },
            step => panic!("{step:?} is no read"),
        };
        self.step(event);
    }

    fn tell_focus(&mut self) {
        let (items, controls) = (&self.screen.items, &self.screen.header.controls);
        let event = match self.screen.focus {
            Focus::Nothing => return,
            Focus::Card(index) => grid_content::Event::Focus {
                index: Some(index),
                last_visible: None,
                name: items[index].name.clone(),
            },
            Focus::Pill(index) => grid_content::Event::ControlFocus {
                index,
                name: controls[index].name.clone(),
            },
            Focus::Button => grid_content::Event::Focus {
                index: None,
                last_visible: None,
                name: "Retry".to_owned(),
            },
        };
        self.drawn(event);
    }

    /// The viewer or the drawn page did something.
    fn drawn(&mut self, event: grid_content::Event) {
        let line = self.screen.line;
        self.step(Event::Drawn { event, line });
    }

    fn focus_card(&mut self, index: usize, line: usize) {
        self.screen.focus = Focus::Card(index);
        self.screen.line = line;
        self.tell_focus();
    }

    fn near_end(&mut self) {
        let index = self.screen.items.len() - 1;
        self.drawn(grid_content::Event::NearEnd {
            index,
            last_visible: None,
        });
    }

    /// Focus goes to the pill with this name's start, and presses it.
    fn press(&mut self, pill: &str) {
        let mut controls = self.screen.header.controls.iter();
        let index = controls
            .position(|control| control.label.starts_with(pill))
            .expect(pill);
        self.screen.focus = Focus::Pill(index);
        self.tell_focus();
        self.drawn(grid_content::Event::Control { index });
    }

    fn told(&mut self, told: Told) {
        self.step(Event::Told(told));
    }

    /// The menu as the host shows it.
    fn menu(&self) -> Option<menu::Shown> {
        let mut shown = None;
        for request in &self.asked {
            match request {
                Request::ShowMenu(menu) => shown = Some(menu.clone()),
                Request::UpdateMenu { rows } => {
                    let menu: &mut menu::Shown = shown.as_mut().expect("a menu is open");
                    assert_eq!(menu.rows.len(), rows.len());
                    menu.rows.clone_from(rows);
                }
                Request::CloseMenu => shown = None,
                _ => {}
            }
        }
        shown
    }

    /// Chooses the row with this title in the open menu.
    fn choose(&mut self, title: &str) {
        let menu = self.menu().expect("a menu is open");
        let row = menu
            .rows
            .iter()
            .position(|row| row.title == title)
            .expect(title);
        self.told(Told::MenuChosen { row });
    }

    fn titles(&self) -> String {
        self.screen
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect()
    }

    fn pills(&self) -> Vec<&str> {
        let controls = self.screen.header.controls.iter();
        controls.map(|control| control.label.as_str()).collect()
    }

    /// The pill with focus.
    fn pill(&self) -> Option<&str> {
        match self.screen.focus {
            Focus::Pill(index) => Some(self.pills()[index]),
            _ => None,
        }
    }

    fn count(&self) -> Option<&str> {
        self.screen.header.count.as_deref()
    }

    fn letters(&self) -> Option<Letters> {
        self.screen.header.letters
    }

    /// The reads of cards so far: their addresses, or the bodies of those that had one.
    fn reads(&self) -> Vec<String> {
        let requests = self.server.requests().into_iter();
        let requests = requests.filter(|request| !request.target.contains("/filters"));
        let text = requests.map(|request| match request.body.is_empty() {
            true => request.target,
            false => String::from_utf8(request.body).unwrap(),
        });
        text.collect()
    }

    fn last_read(&self) -> String {
        self.reads().pop().expect("something was read")
    }
}

impl Screen {
    /// A page that was just made: its skeleton.
    fn new() -> Self {
        Self {
            items: Vec::new(),
            header: Header::default(),
            state: State::Loading,
            action: None,
            more: More::Idle,
            focus: Focus::Nothing,
            line: 0,
            drawings: 0,
        }
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Header(header) => {
                self.header = header;
                if let Focus::Pill(index) = self.focus {
                    self.focus = match self.header.controls.len() {
                        0 => Focus::Nothing,
                        pills => Focus::Pill(index.min(pills - 1)),
                    };
                }
            }
            Draw::State(state) => {
                self.state = state;
                self.focus = match (&self.state, self.focus) {
                    (State::Content, Focus::Pill(pill)) => Focus::Pill(pill),
                    (State::Content, _) if self.items.is_empty() => Focus::Nothing,
                    (State::Content, Focus::Card(card)) => Focus::Card(card),
                    (State::Content, _) => Focus::Card(0),
                    (State::Error { .. }, _) => Focus::Button,
                    // Nothing else can take it.
                    _ if self.header.controls.is_empty() => Focus::Nothing,
                    (_, Focus::Pill(pill)) => Focus::Pill(pill),
                    _ => Focus::Pill(0),
                };
            }
            Draw::Action(action) => self.action = action,
            Draw::More(more) => self.more = more,
            Draw::Items {
                drawn,
                append,
                focus,
            } => {
                assert!(!append || focus.is_none());
                if append {
                    self.items.extend(drawn.items);
                } else {
                    self.items = drawn.items;
                    self.drawings += 1;
                    if let Focus::Card(_) = self.focus {
                        self.focus = Focus::Nothing;
                    }
                }
                if let Some((index, line)) = focus {
                    self.focus = Focus::Card(index);
                    self.line = line;
                }
            }
            Draw::Card { index, item } => self.items[index] = item,
            Draw::FocusItem(index) => {
                assert!(index < self.items.len());
                self.focus = Focus::Card(index);
            }
            Draw::FocusControl(index) => {
                assert!(index < self.header.controls.len());
                self.focus = Focus::Pill(index);
            }
        }
    }
}
