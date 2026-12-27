//! The shell: the bar over the root pages with its menus, and which root page is under it (docs/rust-app-plan.md, step 6;
//! ui-components.md B.4, behavior-spec TB-1 to TB-9 and BK-1 to BK-6).
//!
//! It is a page to the runtime, and lives as long as the profile is open. Unlike the others it is on screen together with
//! another page, the one under its bar. Its focus is the bar's: the keys are the shell's while the host's focus is there.

mod back;
mod bar;
pub mod calls;
mod choices;
pub mod keys;
pub mod library_menu;
pub mod profile_menu;
mod reads;
pub mod root;
mod show;
pub mod tabs;

use std::time::Duration;

use bale_core::catalog::address::Address;
use serde::Deserialize;
use ui::input::Action as Press;
pub use ui::shell_content::Event as Drawn;

use self::calls::{Call, Chosen};
use self::keys::{Anchor, Key, ShellModel};
use self::library_menu::{LibraryMenu, WithCollections};
use self::profile_menu::Others;
use self::root::Root;
pub use self::show::Draw;
use self::tabs::{LibraryTab, Tab};
use crate::host::{Attach, Request, Told};
use crate::page::{self, Page, Tickets};

pub type Event = page::Event<Drawn, Call>;
pub type Step = page::Step<Draw, Call>;

/// The key of the avatar's picture.
const PICTURE: &str = "avatar";

/// The dwell on a tab ([`keys::DWELL_MS`]).
const DWELL: u8 = 1;
/// A library's sections come once focus rests on it (SiloTheme.swift).
const FOLLOW: u8 = 2;
const FOLLOW_AFTER: Duration = Duration::from_millis(150);
/// A menu that closed has faded out, and its surfaces can go.
const FADE: u8 = 3;
const FADE_AFTER: Duration = Duration::from_millis(300);

/// Whose shell it is, from the host's JSON.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Start {
    /// The open profile's id.
    pub profile: Option<String>,
    /// What the menu calls the viewer.
    pub name: String,
    /// What the server is called.
    pub server: String,
    /// The address of the profile's picture.
    pub picture: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Menu {
    Library(LibraryMenu),
    ForYou,
    Profile,
}

/// Where the viewer comes back to from a page over the shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Return {
    /// Where the page under the bar was left.
    #[default]
    Page,
    /// The avatar, whose menu opened it.
    Avatar,
    /// Home (TvSettingsScreen.kt onNavigateHome).
    Home,
}

/// What the viewer can say no to, and stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asks {
    SignOut,
    /// Out of Bale: Back came to its end with the focus there.
    Leave(Anchor),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bar {
    Coming,
    Open,
    Down,
}

pub struct Shell {
    start: Start,
    /// [`Attach::viewer`]: the same viewer can come back under another number.
    viewer: u64,
    /// None before the libraries were read, or couldn't be.
    libraries: Option<Vec<LibraryTab>>,
    chosen: Chosen,
    with_collections: WithCollections,
    /// The libraries that are still to be asked about, and those that said yes so far.
    probe: Option<reads::Probe>,
    /// None in the bar before the libraries were read.
    tabs: Vec<Tab>,
    audiobooks: bool,
    selected: Option<Tab>,
    root: Option<Root>,
    /// The host isn't told yet: the shell was covered when it changed.
    is_root_due: bool,

    is_offline: bool,
    bar: Bar,
    keys: ShellModel,
    /// The model's time. It counts what happens: the runtime keeps the time.
    moment: u64,
    has_host_focus: bool,
    /// The host was asked for its focus, and hasn't said yet that it is here.
    wants_host_focus: bool,
    menu: Option<Menu>,
    /// The dwell that the runtime waits for, by its end.
    dwell: Option<u64>,
    /// Focus moved in the bar: a screen reader is told where to.
    says_focus: bool,
    /// The library with focus has no sections beside it yet.
    follow: Option<u64>,
    /// A menu is fading out.
    fade: Option<u64>,
    tickets: Tickets,

    requests: bool,
    others: Others,
    comes_back_to: Return,
    /// The question that the viewer is asked.
    asks: Option<Asks>,
    is_signing_out: bool,
    is_on_screen: bool,
    was_open: bool,
    /// What the host is to do once the shell is on screen again.
    owed: Vec<Request>,
    drawn: show::Shown,
    steps: Vec<Step>,
}

impl Shell {
    pub fn new(start: Start) -> Self {
        Self {
            start,
            viewer: 0,
            libraries: None,
            chosen: Chosen::new(),
            with_collections: None,
            probe: None,
            tabs: Vec::new(),
            audiobooks: false,
            selected: None,
            root: None,
            is_root_due: false,
            is_offline: false,
            bar: Bar::Coming,
            keys: ShellModel::default(),
            moment: 0,
            has_host_focus: false,
            wants_host_focus: false,
            menu: None,
            dwell: None,
            says_focus: false,
            follow: None,
            fade: None,
            tickets: Tickets::default(),
            requests: false,
            others: Others::default(),
            comes_back_to: Return::default(),
            asks: None,
            is_signing_out: false,
            is_on_screen: false,
            was_open: false,
            owed: Vec::new(),
            drawn: show::Shown::default(),
            steps: Vec::new(),
        }
    }

    /// The page under the bar.
    pub fn root(&self) -> Option<&Root> {
        self.root.as_ref()
    }

    /// The shell comes on screen, for the first time or back from what covered it.
    fn open(&mut self, attach: &Attach) {
        self.is_on_screen = true;
        self.is_signing_out = false;
        self.drawn = show::Shown::default();
        self.is_offline = attach.is_offline;
        self.viewer = attach.viewer;
        self.retry_bar();
        self.show_picture();
        self.call(Call::ServerAccent);
        self.call(Call::Ratings);
        self.read_requests();
        if !std::mem::replace(&mut self.was_open, true) {
            self.audiobooks = attach.audiobooks;
            self.call(Call::Profiles);
            self.call(Call::Libraries {
                profile: self.start.profile.clone(),
            });
            return;
        }
        if self.comes_back_to == Return::Home {
            self.comes_back_to = Return::Page;
            // It is a switch in Settings.
            self.audiobooks = attach.audiobooks;
            self.show_tabs();
            if self.selected != Some(Tab::Home) {
                self.select(Tab::Home);
            }
        }
        for request in std::mem::take(&mut self.owed) {
            self.ask(request);
        }
        if std::mem::take(&mut self.is_root_due) {
            self.ask_for_root();
        }
        if self.with_collections.is_none() {
            self.probe_collections();
        }
    }

    /// Something covers it, or the viewer left the profile.
    fn close(&mut self) {
        self.is_on_screen = false;
        self.probe = None;
        self.follow = None;
        self.has_host_focus = false;
        self.wants_host_focus = false;
        self.close_menu();
        self.keys.leave();
    }

    fn on_told(&mut self, told: &Told) {
        match told {
            Told::Foreground => {
                self.retry_bar();
                self.read_requests();
            }
            Told::Reachability { is_offline } => self.is_offline = *is_offline,
            Told::RestoreFocus => self.restore_focus(),
            Told::LeftUp => self.on_left_up(),
            Told::PageShown => self.retry_bar(),
            Told::NothingToRecommend => self.show_stand_in(),
            Told::SigningOut => self.is_signing_out = true,
            Told::Stays => self.on_stays(),
            #[cfg(any(test, feature = "debug-probes"))]
            Told::ShowRequestsSample => self.show_requests_sample(),
            _ => {}
        }
    }

    /// The question is closed, and the viewer said no.
    fn on_stays(&mut self) {
        match self.asks.take() {
            // The avatar, not the menu's old row (TvMainShell.kt dismissProfileMenu).
            Some(Asks::SignOut) if !self.is_signing_out => self.return_to_avatar(),
            Some(Asks::Leave(anchor)) => _ = self.enter(anchor, true),
            _ => {}
        }
    }

    fn show_picture(&mut self) {
        let picture = self.start.picture.as_deref().and_then(Address::web);
        self.steps
            .push(Step::Pictures(vec![(PICTURE.to_owned(), picture)]));
    }

    fn on_drawn(&mut self, event: Drawn) {
        match event {
            Drawn::BarOpened => self.bar = Bar::Open,
            Drawn::BarFailed => self.lose_bar(),
            Drawn::MenuFailed => self.close_onto_anchor(),
        }
    }

    fn on_time_up(&mut self, timer: u8, ticket: u64) {
        match timer {
            DWELL if self.keys.deadline() == Some(ticket) => {
                let actions = self.keys.tick(ticket);
                self.act(actions);
            }
            FOLLOW if self.follow == Some(ticket) => self.follow_library(),
            FADE if self.fade == Some(ticket) && self.drawn.menu.is_none() => {
                self.steps.push(Step::Draw(Draw::MenuGone));
            }
            _ => {}
        }
    }

    fn ask(&mut self, request: Request) {
        self.steps.push(Step::Ask(request));
    }

    /// The host hears of it now, or when the shell comes back.
    fn ask_or_owe(&mut self, request: Request) {
        if self.is_on_screen {
            self.ask(request);
        } else {
            self.owed.push(request);
        }
    }

    fn call(&mut self, call: Call) {
        self.steps.push(Step::Call(call));
    }

    fn finish(&mut self) -> Vec<Step> {
        // The menu went with what the viewer chose, and the model wasn't told.
        if self.menu.is_none() && self.keys.open().is_some() {
            self.keys.closed();
        }
        if self.is_on_screen {
            self.show();
        }
        std::mem::take(&mut self.steps)
    }
}

impl Page for Shell {
    type Drawn = Drawn;
    type Draw = Draw;
    type Call = Call;

    fn step(&mut self, event: Event) -> Vec<Step> {
        match event {
            Event::Open { attach, .. } => self.open(&attach),
            Event::Close => self.close(),
            Event::Answered { call, answer } => self.on_answer(call, answer),
            _ if !self.is_on_screen => {}
            Event::HostFocus(has_focus) => self.on_host_focus(has_focus),
            Event::Drawn { event, .. } => self.on_drawn(event),
            Event::TimeUp { timer, ticket } => self.on_time_up(timer, ticket),
            Event::Told(told) => self.on_told(&told),
            Event::Field(_) | Event::Outdated => {}
        }
        self.finish()
    }

    /// Nothing drawn has a focus of its own: every key is the shell's.
    fn is_beside(&self) -> bool {
        true
    }

    /// An open menu closes before the page under the bar hears of Back.
    fn takes_back(&self) -> bool {
        self.menu.is_some()
    }

    fn key_beside(&mut self, key: Press) -> Option<Vec<Step>> {
        self.press(key).then(|| self.finish())
    }

    fn repeats_select(&self) -> bool {
        true
    }

    fn menu_beside(&mut self) -> Option<Vec<Step>> {
        self.press_in_bar(Key::Menu);
        Some(self.finish())
    }

    fn back_from_below(&mut self, has_focus: bool) -> Option<Vec<Step>> {
        self.go_back(has_focus).then(|| self.finish())
    }

    fn describe(&self) -> String {
        self.description()
    }
}

#[cfg(test)]
mod tests;
