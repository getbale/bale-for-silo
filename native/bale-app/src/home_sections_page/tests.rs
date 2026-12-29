//! The page against a server.

mod adding;
mod moves;
mod options;
mod saving;

use bale_core::test_http::Reply;
use serde_json::{Value, json};
use ui::home_sections_content::Mode as Drawn;
use ui::input::Action;

use super::*;
use crate::host::MenuRow;
use crate::test_visit::home_sections::SectionsScreen;
use crate::test_visit::{self, attach};

type Visit = test_visit::Visit<HomeSectionsPage, SectionsScreen, Library>;

const REST: &str = "Select to move this row · Right for row options · Back when done";

/// The server's layout of Home, and what it says of the rows.
struct Library {
    rows: Vec<Value>,
    saved: Vec<Value>,
    sections: Vec<Value>,
    recipes: Value,
    collections: Vec<Value>,
    library_collections: Vec<Value>,
    refuses: Vec<&'static str>,
}

/// One of the server's: "movies" is Movies.
fn row(id: &str, position: i64) -> Value {
    let title = format!("{}{}", id[..1].to_uppercase(), &id[1..]);
    json!({ "id": id, "section_type": "recently_added", "title": title, "default_title": title, "featured": false,
        "item_limit": 20, "hidden": false, "is_custom": false, "customized": false, "position": position })
}

fn with(mut row: Value, changes: Value) -> Value {
    let changes = changes.as_object().unwrap().clone();
    row.as_object_mut().unwrap().extend(changes);
    row
}

fn hidden(row: Value) -> Value {
    with(row, json!({ "hidden": true }))
}

fn own(row: Value) -> Value {
    with(row, json!({ "is_custom": true, "customized": true }))
}

impl Library {
    /// Movies, Series, Anime, a hidden Moods between them, and Mine, which the profile added.
    fn new() -> Self {
        let mine = json!({ "id": "mine", "section_id": "", "hidden": false, "removed": false, "is_user_added": true,
            "user_section_type": "recently_added", "user_title": "Mine", "position": 4 });
        let moods =
            json!({ "id": "of-moods", "section_id": "moods", "hidden": true, "removed": false });
        Self {
            rows: vec![
                row("movies", 0),
                hidden(row("moods", 1)),
                row("series", 2),
                row("anime", 3),
                own(row("mine", 4)),
            ],
            saved: vec![moods, mine],
            sections: Vec::new(),
            recipes: json!({}),
            collections: Vec::new(),
            library_collections: Vec::new(),
            refuses: Vec::new(),
        }
    }

    fn of(rows: Vec<Value>) -> Self {
        Self {
            rows,
            saved: Vec::new(),
            ..Self::new()
        }
    }
}

fn ok(answer: &Value) -> Reply {
    Reply::ok(answer.to_string().into_bytes())
}

impl test_visit::Library for Library {
    fn answer(&self, target: &str, body: &[u8]) -> Reply {
        let path = target.split('?').next().unwrap();
        if self.refuses.contains(&path) {
            return Reply::status(500);
        }
        ok(&match path {
            "/api/v2/profile/sections/settings" => json!({ "items": self.rows }),
            "/api/v2/profile/sections" if body.is_empty() => json!({ "items": self.saved }),
            "/api/v2/home/sections" => json!({ "sections": self.sections }),
            "/api/v2/sections/recipes" => self.recipes.clone(),
            "/api/v2/collections" => json!({ "items": self.collections }),
            "/api/v2/user/libraries" => {
                json!({ "items": [{ "id": "1", "type": "movies", "name": "Films" }] })
            }
            "/api/v2/library/1/collections" => json!({ "collections": self.library_collections }),
            _ => json!({}),
        })
    }
}

impl Visit {
    fn open(library: Library) -> Self {
        let mut visit = Self::of(HomeSectionsPage::default(), library);
        visit.enter();
        visit
    }

    fn hint(&self) -> &str {
        &self.screen.content.hint
    }

    fn message(&self) -> Option<&str> {
        self.screen.content.message.as_deref()
    }

    /// The rows of the open menu, without what only some of them say.
    fn offered(&self) -> Vec<String> {
        let menu = self.menu().expect("a menu is open");
        menu.rows.into_iter().map(|row| row.title).collect()
    }

    fn has_left(&self) -> bool {
        self.asked.contains(&Request::GoBack)
    }

    /// The bodies of what was saved.
    fn saves(&self) -> Vec<Value> {
        let requests = self.server.requests().into_iter();
        let saves = requests.filter(|request| request.method == "PUT");
        saves
            .map(|save| {
                assert_eq!(save.target, "/api/v2/profile/sections?scope=home");
                serde_json::from_slice(&save.body).unwrap()
            })
            .collect()
    }

    fn resets(&self) -> usize {
        let requests = self.server.requests();
        let resets = requests.iter().filter(|request| request.method == "DELETE");
        resets.count()
    }
}

#[test]
fn the_rows_come_as_the_profile_has_them_with_the_hidden_ones_last() {
    let mut visit = Visit::of(HomeSectionsPage::default(), Library::new());
    visit.is_slow = true;
    visit.enter();
    let title = "Customize Home".to_owned();
    assert_eq!(visit.asked[0], Request::Page { title });
    assert_eq!(visit.screen.content.title, "Customize Home");
    assert_eq!(visit.screen.content.pills, ["Add row", "Options", "Done"]);
    assert_eq!(visit.message(), Some("Loading Home rows…"));
    assert_eq!(visit.hint(), "");
    assert_eq!(visit.screen.content.mode, Drawn::Loading);
    assert_eq!(visit.screen.focus_name(), "Done");
    visit.answer();
    visit.answer();
    assert_eq!(
        visit.screen.rows(),
        ["Movies", "Series", "Anime", "Mine", "Moods"]
    );
    let content = &visit.screen.content;
    assert_eq!((content.visible, &*content.heading), (4, "HIDDEN (1)"));
    assert_eq!((content.mode, &*content.hint), (Drawn::Rest, REST));
    assert!(content.message.is_none() && !content.hint_error);
    let tags: Vec<&str> = content.rows.iter().map(|row| &*row.tag).collect();
    assert_eq!(tags, ["Server", "Server", "Server", "Yours", "Server"]);
    assert_eq!(content.rows[4].label, "Moods, Server, Hidden");
    let spoken = visit.said.last().unwrap();
    assert_eq!(spoken, &(Some(0), "Movies, Server".to_owned()));
    let place = visit.in_row.as_ref().map(|at| (at.index, at.count));
    assert_eq!(place, Some((0, 5)));
}

fn movies_on_home() -> Library {
    let picture = |name: &str| format!("https://pictures.test/{name}");
    let item = |name: &str| json!({ "content_id": name, "type": "movie", "title": name, "poster_url": picture(name) });
    let items: Vec<Value> = ["a", "b", "c", "d"].into_iter().map(item).collect();
    Library {
        sections: vec![
            json!({ "id": "movies", "title": "Summer Movies", "section_type": "recently_added",
                "total_count": 1284, "items": items }),
            json!({ "id": "series", "title": "", "section_type": "recently_added", "items": [item("e")] }),
        ],
        ..Library::new()
    }
}

#[test]
fn a_row_shows_its_name_count_and_pictures_on_home() {
    let mut visit = Visit::open(movies_on_home());
    let rows = &visit.screen.content.rows;
    assert_eq!(rows[0].name, "Summer Movies");
    assert_eq!(rows[0].count, "1,284 titles");
    assert_eq!(rows[0].label, "Summer Movies, Server, 1,284 titles");
    assert_eq!(rows[0].thumbs.len(), 3);
    // A row that Home doesn't name has its own name.
    assert_eq!((&*rows[1].name, &*rows[1].count), ("Series", "1 title"));
    assert_eq!((&*rows[2].count, rows[2].thumbs.len()), ("", 0));

    let known = rows[0].thumbs[1].clone();
    let keys = json!([known, "another"]).to_string();
    let steps = visit.page.step(page::Event::Drawn {
        event: home_sections_content::Event::Want(keys),
        place: 0,
    });
    let [Step::Pictures(pictures)] = &steps[..] else {
        panic!("{steps:?}");
    };
    let [(first, Some(address)), (second, None)] = &pictures[..] else {
        panic!("{pictures:?}");
    };
    assert_eq!((first, second.as_str()), (&known, "another"));
    assert_eq!(address.url(), known);
}

#[test]
fn home_is_asked_for_its_rows_only_when_nobody_read_it_yet() {
    let mut visit = Visit::open(movies_on_home());
    let homes = |visit: &Visit| {
        let requests = visit.requests().into_iter();
        let homes = requests.filter(|request| request.starts_with("/api/v2/home/sections"));
        homes.count()
    };
    assert_eq!(homes(&visit), 1);
    visit.come_back();
    assert_eq!(homes(&visit), 1);
    assert_eq!(visit.screen.rows()[0], "Summer Movies");
}

/// The rows don't wait for Home, and don't need it.
#[test]
fn a_layout_that_failed_is_read_once_more_when_the_server_is_back() {
    let mut library = Library::new();
    library.refuses.push("/api/v2/profile/sections/settings");
    let mut visit = Visit::open(library);
    assert_eq!(visit.message(), Some(LOAD_FAILED));
    visit.told(Told::ServerBack);
    assert_eq!(visit.message(), Some(LOAD_FAILED));
    visit.library().refuses.clear();
    visit.told(Told::ServerBack);
    assert_ne!(visit.message(), Some(LOAD_FAILED));
    let reads = visit.server.requests().len();
    visit.told(Told::ServerBack);
    assert_eq!(visit.server.requests().len(), reads);
}

#[test]
fn the_previews_may_come_late_or_not_at_all() {
    let mut visit = Visit::of(HomeSectionsPage::default(), movies_on_home());
    visit.is_slow = true;
    visit.enter();
    visit.answer_at(1);
    assert_eq!(visit.screen.rows()[0], "Movies");
    visit.on_row("Series", Action::Up);
    visit.key(Action::Down);
    visit.answer();
    assert_eq!(visit.screen.rows()[0], "Summer Movies");
    assert_eq!(visit.screen.focus_name(), "Series, Server, 1 title");

    let mut without = movies_on_home();
    without.refuses.push("/api/v2/home/sections");
    let visit = Visit::open(without);
    assert_eq!(visit.screen.rows()[0], "Movies");
    assert_eq!(visit.hint(), REST);
}

#[test]
fn a_layout_that_cant_be_read_leaves_the_way_out_and_the_reset() {
    let mut library = Library::new();
    library.refuses.push("/api/v2/profile/sections/settings");
    let mut visit = Visit::open(library);
    let failed = "Couldn’t load your Home rows. Try again when the server is reachable.";
    assert_eq!(visit.message(), Some(failed));
    assert_eq!(visit.hint(), "Back when done");
    assert_eq!(visit.screen.focus_name(), "Done");
    assert!(visit.screen.content.rows.is_empty());
    visit.press("Add row");
    assert_eq!(visit.menu(), None);
    visit.press("Options");
    assert_eq!(visit.offered(), ["Reset to server default"]);
    visit.told(Told::MenuBack);
    visit.key(Action::Back);
    assert!(visit.has_left() && visit.saves().is_empty());
}

#[test]
fn a_page_without_rows_says_so() {
    let visit = Visit::open(Library::of(Vec::new()));
    let empty = "No rows on this page yet. Select Add row to add your first row.";
    assert_eq!(visit.message(), Some(empty));
    assert_eq!(visit.screen.focus_name(), "Add row");
    assert_eq!(visit.hint(), REST);
}

#[test]
fn the_page_of_a_viewer_who_left_shows_and_asks_nothing() {
    let mut visit = Visit::of(HomeSectionsPage::default(), Library::new());
    visit.enter_as(Attach {
        current: false,
        ..attach()
    });
    assert_eq!(visit.screen.content, Content::default());
    assert!(visit.requests().is_empty());
}

#[test]
fn a_new_visit_starts_anew() {
    let mut visit = Visit::open(Library::new());
    visit.on_row("Anime", Action::Select);
    visit.key(Action::Up);
    assert_eq!(visit.screen.rows()[1], "Anime");
    visit.come_back();
    assert_eq!(visit.screen.rows()[1], "Series");
    assert_eq!(visit.screen.focus_name(), "Movies, Server");
    assert_eq!(visit.screen.content.mode, Drawn::Rest);
}
