//! The way between the pages, with a session and pages that the tests pretend.

mod accounts;
mod back;
mod entries;
mod player;
mod previews;
mod profiles;
mod shell_pages;
mod sign_in;
mod start;
mod targets;
mod titles;

use super::host::{Answer, Call, Host, Lead, Taken, Taker, Viewer};
use super::target::{Target, Title};
use super::*;
use crate::host::Viewer as Profile;
use crate::shell::root::{Over, Root};
use crate::sign_in_page::Opens;

/// The session, and the pages as far as Back goes.
struct Session {
    viewer: Option<Viewer>,
    logins: u64,
    /// By its number from 1 on.
    pages: Vec<Target>,
    lead: Option<Lead>,
    /// The profile that opens without a question.
    automatic: Option<String>,
    closed: Option<String>,
    /// The account that is open.
    account: Option<String>,
    /// Calls that go wrong, by what they are.
    failing: Vec<&'static str>,
    has_saved_login: bool,
    /// The account or the server that goes is the open one.
    was_open: bool,
    /// What has a use for Back.
    takers: Vec<Taker>,
    undrawn: Vec<u64>,
    calls: Vec<Call>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            viewer: None,
            logins: 0,
            pages: Vec::new(),
            lead: Some(Lead::Account),
            automatic: Some("sam".to_owned()),
            closed: None,
            account: Some("one".to_owned()),
            failing: Vec::new(),
            has_saved_login: false,
            was_open: false,
            takers: Vec::new(),
            undrawn: Vec::new(),
            calls: Vec::new(),
        }
    }
}

impl Session {
    fn sign_in(&mut self, profile: Option<&str>) {
        self.logins += 1;
        self.viewer = Some(Viewer {
            session: self.logins,
            profile: profile.map(str::to_owned),
        });
    }

    fn profile(&mut self) -> Option<&mut Option<String>> {
        self.viewer.as_mut().map(|viewer| &mut viewer.profile)
    }

    fn act_as(&mut self, profile: Option<String>) {
        if let Some(open) = self.profile() {
            *open = profile;
        }
    }
}

/// What a call is called.
fn name(call: &Call) -> String {
    let shown = format!("{call:?}");
    let mut name = String::new();
    for letter in shown.chars().take_while(|letter| letter.is_alphabetic()) {
        if letter.is_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}

impl Host for Session {
    fn viewer(&self) -> Option<Viewer> {
        self.viewer.clone()
    }

    fn make(&mut self, target: &Target, _: Option<u64>) -> Option<u64> {
        self.pages.push(target.clone());
        Some(self.pages.len() as u64)
    }

    fn call(&mut self, call: Call) -> Answer {
        let has_failed = self.failing.contains(&&*name(&call));
        let mut answer = Answer {
            is_done: !has_failed,
            has_failed,
            ..Answer::default()
        };
        if !has_failed {
            match &call {
                Call::OpenPage => {
                    answer.opens = self.lead;
                    if self.lead == Some(Lead::Account) {
                        let automatic = self.automatic.clone();
                        self.sign_in(automatic.as_deref());
                    }
                }
                Call::OpenSaved { .. } => {
                    answer.is_done = self.has_saved_login;
                    if self.has_saved_login {
                        self.sign_in(None);
                    }
                }
                Call::AutomaticProfile => answer.profile.clone_from(&self.automatic),
                Call::UseProfile { id } => self.act_as(id.clone()),
                Call::OpenProfile { profile, .. } => self.act_as(Some(profile.id.clone())),
                Call::CloseProfile => {
                    self.closed = self.profile().and_then(Option::take);
                    answer.profile.clone_from(&self.closed);
                }
                Call::ReopenProfile => {
                    let closed = self.closed.take();
                    self.act_as(closed);
                }
                Call::LeaveProfile => self.act_as(None),
                Call::IsOpenAccount { account, .. } => {
                    answer.is_done = self.account.as_ref() == Some(account);
                }
                Call::SwitchAccount { .. } | Call::SaveServer { .. } => self.viewer = None,
                Call::RemoveServer { .. } => {
                    answer.was_open = self.was_open;
                    if self.was_open {
                        self.viewer = None;
                    }
                }
                _ => {}
            }
        }
        self.calls.push(call);
        answer
    }

    fn takes_back(&mut self, whose: Taker) -> Taken {
        if matches!(whose, Taker::Page(page) if self.undrawn.contains(&page)) {
            Taken::IsNotDrawn
        } else if self.takers.contains(&whose) {
            Taken::Yes
        } else {
            Taken::No
        }
    }
}

/// The app, as its viewer goes through it.
#[derive(Default)]
struct App {
    session: Session,
    way: Navigation,
    /// Since they were last looked at.
    steps: Vec<Step>,
    ended: Vec<u64>,
}

impl App {
    /// On Home, whose page is under the bar.
    fn at_home() -> Self {
        let mut app = Self::default();
        app.tell(Event::Start);
        app.show_root(Root::Home);
        app.rest();
        app
    }

    /// On Settings › Accounts, over Settings and the shell.
    fn at_accounts() -> Self {
        let mut app = Self::at_home();
        app.over(Over::Settings);
        app.ask(Request::Accounts);
        app.rest();
        app
    }

    /// On sign-in, for a new server.
    fn at_address() -> Self {
        let mut app = Self {
            session: Session {
                lead: Some(Lead::Address),
                ..Session::default()
            },
            ..Self::default()
        };
        app.tell(Event::Start);
        app.rest();
        app
    }

    fn take(&mut self, steps: Vec<Step>) {
        for step in steps {
            if let Step::End(pages) = &step {
                self.ended.extend(pages);
            }
            self.steps.push(step);
        }
    }

    fn tell(&mut self, event: Event) {
        let steps = self.way.step(event, &mut self.session);
        self.take(steps);
    }

    /// The page on screen asks, or the one under the bar.
    fn ask(&mut self, request: Request) {
        let page = match self.way.screen().unwrap() {
            Screen::Shell { under, .. } => under.unwrap(),
            Screen::Page(page) => page,
            Screen::Player => panic!("the player asks for nothing"),
        };
        self.asks(page, request);
    }

    fn asks(&mut self, page: u64, request: Request) {
        let request = Box::new(request);
        assert!(Navigation::takes(&request), "{request:?}");
        self.tell(Event::Asked { page, request });
    }

    /// The shell asks.
    fn shell_asks(&mut self, request: Request) {
        let shell = self.shell();
        self.asks(shell, request);
    }

    fn show_root(&mut self, root: Root) {
        self.shell_asks(Request::ShowRoot { root });
    }

    fn over(&mut self, page: Over) {
        self.shell_asks(Request::OpenOver { page });
        self.rest();
    }

    fn open_title(&mut self, id: &str) {
        self.ask(Request::Title {
            content_id: id.to_owned(),
            kind: None,
            library: None,
        });
        self.rest();
    }

    fn shell(&self) -> u64 {
        match self.way.screen() {
            Some(Screen::Shell { shell, .. }) => shell,
            screen => panic!("no shell: {screen:?}"),
        }
    }

    /// Every fade is over, and nobody looks at what was done any more.
    fn rest(&mut self) {
        self.tell(Event::Faded {
            is_under_bar: false,
        });
        self.tell(Event::Faded { is_under_bar: true });
        self.steps.clear();
        self.session.calls.clear();
    }

    fn back(&mut self) -> bool {
        let (is_taken, steps) = self.way.back(&mut self.session);
        self.take(steps);
        is_taken
    }

    /// The page on screen; the shell when it is that.
    fn on_screen(&self) -> &Target {
        let id = match self.way.screen().unwrap() {
            Screen::Shell { shell, .. } => shell,
            Screen::Page(page) => page,
            Screen::Player => panic!("the player is on screen"),
        };
        self.way.target(id).unwrap()
    }

    /// How many pages Back can go through, the one on screen too.
    fn depth(&self) -> usize {
        self.way.depth()
    }

    /// How the last screen came: whether as a way back, and whether at once.
    fn shown(&self) -> (bool, bool) {
        let shown = self.steps.iter().rev().find_map(|step| match step {
            Step::Show {
                is_back,
                is_at_once,
                ..
            } => Some((*is_back, *is_at_once)),
            _ => None,
        });
        shown.expect("nothing was shown")
    }

    fn told(&self) -> Vec<(u64, &Told)> {
        let told = self.steps.iter().filter_map(|step| match step {
            Step::Tell { page, told } => Some((*page, told)),
            _ => None,
        });
        told.collect()
    }

    /// What the session was asked, in this order, but for what every change of the screen asks.
    fn called(&self) -> Vec<String> {
        let later = self.steps.iter().filter_map(|step| match step {
            Step::Call(call) => Some(call),
            _ => None,
        });
        let every_time = [Call::CloseQuestion, Call::ShellComes];
        let calls = self.session.calls.iter().chain(later);
        let calls = calls.filter(|call| !every_time.contains(call));
        calls.map(name).collect()
    }

    /// Whether this was asked.
    fn has_called(&self, wanted: &Call) -> bool {
        let later = self.steps.iter().filter_map(|step| match step {
            Step::Call(call) => Some(call),
            _ => None,
        });
        self.session
            .calls
            .iter()
            .chain(later)
            .any(|call| call == wanted)
    }

    fn page(&self) -> u64 {
        match self.way.screen() {
            Some(Screen::Page(page)) => page,
            screen => panic!("no page: {screen:?}"),
        }
    }
}

fn title(id: &str) -> Target {
    Target::Title(Title {
        id: id.to_owned(),
        ..Title::default()
    })
}

fn sam() -> Profile {
    Profile {
        id: "sam".to_owned(),
        name: "Sam".to_owned(),
        picture: None,
    }
}

fn who_is_watching() -> Target {
    Target::who_is_watching(false, None)
}
