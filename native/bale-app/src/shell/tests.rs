//! The shell against a server.

mod back;
mod choices;
mod menus;
mod offline;
mod reads;
mod visits;

use bale_core::test_http::Reply;
use serde_json::{Value, json};

use super::keys::Focus as KeyFocus;
use super::root::{Entry, Over};
use super::*;
use crate::grid_page::source::Source;
use crate::host::BarItemKind;
use crate::page::Call as _;
use crate::test_visit::{self, attach};
use ui::{cascade, shell_content as content};

type Visit = test_visit::Visit<Shell, ShellScreen, Server>;

const BRANDING: &str = "/api/v2/theme/branding";
const RATINGS: &str = "/api/v2/capabilities/ratings";
const BADGES: &str = "/api/v2/settings/overlay-config";
const OWN_BADGES: &str = "/api/v2/settings/values/effective";

/// What the server has.
struct Server {
    /// The user's libraries: id, name, type and place.
    libraries: Vec<(&'static str, &'static str, &'static str, i64)>,
    takes_requests: bool,
    kids_have_collections: bool,
    /// The ids of the account's profiles.
    profiles: Vec<&'static str>,
    /// How many profiles there can be.
    limit: Option<i64>,
    /// The server's own colour.
    accent: Option<&'static str>,
    /// What has this in its address can't be read.
    fails: Option<&'static str>,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            libraries: vec![
                ("films", "Films", "movies", 1),
                ("kids", "Kids", "movies", 2),
                ("shows", "Shows", "shows", 3),
                ("serials", "Serials", "series", 4),
            ],
            takes_requests: true,
            kids_have_collections: false,
            profiles: vec!["sam", "robin"],
            limit: None,
            accent: Some("#80c0ff"),
            fails: None,
        }
    }
}

fn ok(body: Value) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.to_string().into_bytes(),
    }
}

impl test_visit::Library for Server {
    fn answer(&self, target: &str, _: &[u8]) -> Reply {
        if self.fails.is_some_and(|part| target.contains(part)) {
            return Reply::status(500);
        }
        if let Some(library) = target.strip_prefix("/api/v2/library/") {
            let id = library.split('/').next().unwrap();
            let has_some = id != "kids" || self.kids_have_collections;
            let collection = json!({ "id": "c", "name": "One" });
            let collections: Vec<_> = has_some.then_some(collection).into_iter().collect();
            return ok(json!({ "collections": collections }));
        }
        match target {
            "/api/v2/user/libraries" => {
                let libraries = self.libraries.iter();
                let items: Vec<_> = libraries
                    .map(|(id, name, kind, place)| {
                        json!({ "id": id, "name": name, "type": kind, "sort_order": place })
                    })
                    .collect();
                ok(json!({ "items": items }))
            }
            "/api/v2/profiles" => {
                let profiles = self.profiles.iter();
                let items: Vec<_> = profiles.map(|id| json!({ "id": id, "name": id })).collect();
                ok(json!({ "items": items, "max_profiles": self.limit }))
            }
            "/api/v2/requests/status" => ok(json!({
                "requests_enabled": self.takes_requests, "allowed": true, "state": "available",
            })),
            BRANDING => ok(json!({ "server_name": "Home server", "accent_color": self.accent })),
            RATINGS => ok(json!({ "state": "available", "sources": [{ "source": "imdb" }] })),
            BADGES => ok(json!({ "enabled": true })),
            target if target.starts_with(OWN_BADGES) => ok(json!({ "items": [] })),
            _ => panic!("the shell doesn't ask for {target}"),
        }
    }
}

/// What is drawn of the shell.
struct ShellScreen {
    bar: Option<content::Bar>,
    menu: Option<content::Menu>,
    profile: Option<content::Profile>,
    /// The surfaces of the last menu are still there.
    has_menu: bool,
    is_offline: bool,
}

impl ShellScreen {
    /// The library whose sections are there, by its place, with their header.
    fn anchor(&self) -> (usize, &str) {
        match &self.menu.as_ref().expect("a menu is open").menu {
            cascade::Menu::Library {
                anchor,
                section_header,
                ..
            } => (*anchor, section_header),
            menu => panic!("{menu:?}"),
        }
    }

    /// How many sections there are.
    fn sections(&self) -> usize {
        match &self.menu.as_ref().expect("a menu is open").menu {
            cascade::Menu::Library { sections, .. } => sections.len(),
            menu => panic!("{menu:?}"),
        }
    }

    fn titles(&self) -> Vec<&'static str> {
        let tabs = self.bar.iter().flat_map(|bar| &bar.tabs);
        tabs.map(|tab| tab.title).collect()
    }

    /// The tab whose page is under the bar.
    fn current(&self) -> Option<&'static str> {
        let mut tabs = self.bar.iter().flat_map(|bar| &bar.tabs);
        tabs.find(|tab| tab.is_current).map(|tab| tab.title)
    }
}

impl test_visit::Screen for ShellScreen {
    type Draw = Draw;
    type Told = Drawn;
    type Focus = ();

    fn new() -> Self {
        Self {
            bar: None,
            menu: None,
            profile: None,
            has_menu: false,
            is_offline: false,
        }
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Bar(bar) => self.bar = Some(bar),
            Draw::Menu(menu) => {
                self.has_menu |= menu.is_some();
                self.menu = menu;
            }
            Draw::MenuGone => self.has_menu = false,
            Draw::Profile(profile) => self.profile = profile,
            Draw::Offline(is_offline) => {
                assert_ne!(self.is_offline, is_offline);
                self.is_offline = is_offline;
            }
        }
    }

    fn focus(&self) {}

    fn focus_told(&self) -> Option<Drawn> {
        None
    }
}

impl Visit {
    /// The shell of the profile "sam", before it is on screen.
    fn new(server: Server) -> Self {
        let start = Start {
            profile: Some("sam".into()),
            name: "sam".into(),
            server: "Home server".into(),
            picture: None,
        };
        Self::of(Shell::new(start), server)
    }

    /// The same, on screen with everything read. Focus is on the page under the bar.
    fn open(server: Server) -> Self {
        let mut shell = Self::new(server);
        shell.enter();
        shell.drawn(Drawn::BarOpened);
        shell
    }

    /// Where the focus is and which menu is open, as the debug server says it.
    fn focus(&self) -> String {
        let text = self.page.focus_text();
        text.strip_prefix("rust shell ").unwrap().to_owned()
    }

    /// The host sends keys here only while its focus is on the bar, and moves it to the page when it is told to.
    fn press(&mut self, key: Press) -> bool {
        let asked = self.asked.len();
        let is_taken = self.press_beside(key);
        self.follow_focus(asked);
        is_taken
    }

    fn follow_focus(&mut self, asked: usize) {
        let mut asked = self.asked[asked..].iter().rev();
        let to_page = asked.find_map(|request| match request {
            Request::EnterRoot { .. } => Some(true),
            Request::FocusPage => Some(false),
            _ => None,
        });
        if to_page == Some(true) {
            self.step(page::Event::HostFocus(false));
        }
    }

    fn press_menu(&mut self) {
        self.take(Page::menu_beside);
    }

    /// Back, as the page under the bar has no use for it. False: Bale asks whether to leave.
    fn back(&mut self, has_focus: bool) -> bool {
        self.take(|shell| shell.back_from_below(has_focus))
    }

    /// The viewer goes up from the page under the bar.
    fn go_up(&mut self) {
        self.step(page::Event::HostFocus(false));
        self.told(Told::LeftUp);
    }

    fn focus_tab(&mut self, title: &str) {
        self.go_up();
        let place = self.screen.titles().iter().position(|tab| *tab == title);
        let place = place.expect(title);
        loop {
            match self.page.keys.focus() {
                Some(KeyFocus::Tab(tab)) if tab == place => return,
                Some(KeyFocus::Tab(tab)) if tab > place => self.press(Press::Left),
                _ => self.press(Press::Right),
            };
        }
    }

    /// Focus has rested on the tab, or on the avatar.
    fn dwell(&mut self) {
        self.time_up_of(DWELL);
    }

    /// The server answers what it was asked, but for the calls of this name.
    fn answer_all_but(&mut self, name: &str) {
        while let Some(call) = self.waiting.iter().position(|call| call.name() != name) {
            self.answer_at(call);
        }
    }

    /// The page under the bar, as the host was asked for it last.
    fn root_shown(&self) -> Root {
        let mut asked = self.asked.iter().rev();
        let root = asked.find_map(|request| match request {
            Request::ShowRoot { root } => Some(root.clone()),
            _ => None,
        });
        root.expect("the host was asked for a page")
    }

    fn times_shown(&self) -> usize {
        let is_root = |request: &&Request| matches!(request, Request::ShowRoot { .. });
        self.asked.iter().filter(is_root).count()
    }

    fn was_asked(&self, request: &Request) -> bool {
        self.asked.contains(request)
    }
}

fn on_tab(title: &str) -> Visit {
    let mut shell = Visit::open(Server::default());
    shell.focus_tab(title);
    shell
}

/// The menu of this tab is open, and focus still on the tab.
fn with_menu(title: &str) -> Visit {
    let mut shell = if title == "Series" {
        Visit::open(one_series_library())
    } else {
        Visit::open(Server::default())
    };
    shell.focus_tab(title);
    shell.dwell();
    shell
}

fn one_series_library() -> Server {
    let mut server = Server::default();
    server.libraries.retain(|library| library.0 != "serials");
    server
}

fn on_avatar() -> Visit {
    let mut shell = on_tab("Calendar");
    shell.press(Press::Right);
    shell
}

/// The profile menu is open, with focus on its first row.
fn with_profile_menu() -> Visit {
    let mut shell = on_avatar();
    shell.press(Press::Select);
    shell
}

/// Goes to the profile menu's row with this name, and chooses it.
fn choose_in_profile(shell: &mut Visit, label: &str) {
    if shell.screen.profile.is_none() {
        shell.focus_tab("Calendar");
        shell.press(Press::Right);
        shell.press(Press::Select);
    }
    let rows = &shell.screen.profile.as_ref().unwrap().rows;
    let row = rows.iter().position(|row| row.label == label);
    for _ in 0..row.expect(label) {
        shell.press(Press::Down);
    }
    shell.press(Press::Select);
}

fn enters(entry: Entry) -> Request {
    Request::EnterRoot { entry }
}

fn opens(page: Over) -> Request {
    Request::OpenOver { page }
}

fn recommended(id: &str, title: &str, scope: &'static str) -> Root {
    Root::Recommended {
        library_id: id.into(),
        title: title.into(),
        media_scope: Some(scope),
    }
}
