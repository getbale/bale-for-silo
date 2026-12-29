//! Runs a page against a server, with a stand-in for the drawn page that holds what is on screen.

pub mod calendar;
mod card_menu;
pub mod detail;
pub mod grid;
pub mod home;
pub mod home_sections;
pub mod landing;
pub mod pictures;
pub mod profiles;
pub mod saved;
pub mod settings;
pub mod signin;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use bale_core::api::{Api, ApiError, Stop};
use bale_core::catalog::wire::Date;
use bale_core::session_memory::Memory;
use bale_core::test_http::{Reply, TestServer};
use bale_core::title_calls::{TitleArguments, Write};
use serde_json::json;
use ui::access::InRow;
use ui::input::Action;
use ui::text_entry::{Field, Notice};

use crate::host::{Attach, Look, Menu, Request, Told};
use crate::page::{self, Call, Page};
use crate::text_fields::Change;

/// What the server has.
pub trait Library: Send + 'static {
    fn answer(&self, target: &str, body: &[u8]) -> Reply;
}

/// The stand-in for a drawn page of native/bale-ui.
pub trait Screen {
    type Draw;
    /// What it tells the page.
    type Told;
    type Focus: PartialEq;

    /// A page that was just made.
    fn new() -> Self;

    fn draw(&mut self, draw: Self::Draw);

    fn focus(&self) -> Self::Focus;

    /// What it says when focus came to where it is; None: nothing has focus.
    fn focus_told(&self) -> Option<Self::Told>;

    /// Where the focused card rests ([`page::Event::Drawn`]).
    fn place(&self) -> usize {
        0
    }

    /// The page times Select and Menu on the cards itself.
    fn times_cards(&self) -> bool {
        false
    }

    /// What it tells of the card that the page has just pressed ([`Self::draw`]).
    fn pressed(&mut self) -> Option<Self::Told> {
        None
    }

    /// The names of the cards, as a screen reader gets them.
    fn names(&self) -> Vec<&str> {
        Vec::new()
    }
}

type Step<P> = page::Step<<P as Page>::Draw, <P as Page>::Call>;
type Event<P> = page::Event<<P as Page>::Drawn, <P as Page>::Call>;

pub struct Visit<P: Page, S, L> {
    pub page: P,
    pub server: TestServer,
    pub library: Arc<Mutex<L>>,
    /// What the calls to the server share. It stays when the page leaves the screen.
    pub memory: Memory,
    pub screen: S,
    /// What the page asked the host for, without the names for the screen reader.
    pub asked: Vec<Request>,
    pub read_ahead: Vec<TitleArguments>,
    /// The profile whose changes the page follows in this visit.
    pub follows: Option<String>,
    /// Calls the server has not answered yet: only with `is_slow`.
    pub waiting: Vec<P::Call>,
    /// The writes among them, by the names of their calls.
    writes: Vec<(&'static str, Write)>,
    pub is_slow: bool,
    /// The page's text fields, with what is in them.
    pub fields: Vec<(Field, String)>,
    /// The field that is typed in.
    pub typing: Option<String>,
    pub is_keyboard_up: bool,
    /// What the page waits for: timers with their tickets, the last one that was started at the end.
    pub waits: Vec<(u8, u64)>,
    /// How long the last one runs.
    pub last_wait: Duration,
    /// The time it is, in Unix seconds.
    pub now: i64,
    /// The login's.
    pub headers: Vec<(String, String)>,
    /// What a screen reader was told of the focus.
    pub said: Vec<(Option<usize>, String)>,
    /// Which one of its row that was, if it was a card.
    pub in_row: Option<InRow>,
}

pub fn day(date: &str) -> Date {
    serde_json::from_value(json!(date)).unwrap()
}

pub fn attach() -> Attach {
    let look = Look {
        ratings: vec!["imdb".into()],
        ..Look::default()
    };
    Attach {
        current: true,
        look,
        audiobooks: true,
        ..Attach::on(day("2026-12-26"))
    }
}

impl<P: Page, S: Screen<Draw = P::Draw, Told = P::Drawn>, L: Library> Visit<P, S, L> {
    /// The page before it is on screen.
    pub fn of(page: P, library: L) -> Self {
        let library = Arc::new(Mutex::new(library));
        let answers = Arc::clone(&library);
        let server = TestServer::start(move |request| {
            let library = answers.lock().unwrap();
            library.answer(&request.target, &request.body)
        });
        Self {
            page,
            server,
            library,
            memory: Memory::default(),
            screen: S::new(),
            asked: Vec::new(),
            read_ahead: Vec::new(),
            follows: None,
            waiting: Vec::new(),
            writes: Vec::new(),
            is_slow: false,
            fields: Vec::new(),
            typing: None,
            is_keyboard_up: false,
            waits: Vec::new(),
            last_wait: Duration::ZERO,
            now: 0,
            headers: Vec::new(),
            said: Vec::new(),
            in_row: None,
        }
    }

    pub fn library(&self) -> MutexGuard<'_, L> {
        self.library.lock().unwrap()
    }

    pub fn enter(&mut self) {
        self.enter_as(attach());
    }

    pub fn enter_as(&mut self, attach: Attach) {
        self.screen = S::new();
        self.step(page::Event::HostFocus(true));
        self.step(page::Event::Open {
            attach: Box::new(attach),
            scale: 2.0,
        });
    }

    /// Off the screen, and back.
    pub fn come_back(&mut self) {
        self.leave();
        self.enter();
    }

    /// The page is off the screen, and what it asked for in this visit has no answer any more.
    pub fn leave(&mut self) {
        self.step(page::Event::Close);
        self.waiting.retain(Call::outlives_the_visit);
        self.waits.clear();
        self.follows = None;
        self.fields.clear();
        self.typing = None;
        self.is_keyboard_up = false;
    }

    pub fn step(&mut self, event: Event<P>) {
        self.update(|page| page.step(event));
    }

    /// The viewer pressed a direction: the page hears of it before the drawn page moves the focus.
    pub fn direction_pressed(&mut self) {
        self.update(Page::direction_pressed);
    }

    fn update(&mut self, change: impl FnOnce(&mut P) -> Vec<Step<P>>) {
        let before = self.screen.focus();
        let asked = self.asked.len();
        self.page.clock(self.now);
        self.page.title_changes(self.memory.titles.changes());
        let steps = change(&mut self.page);
        self.carry_out(steps);
        let wants_focus = self.asked[asked..].contains(&Request::FocusPage);
        // The drawn page posts its events: they come after everything the page did in that step.
        if self.screen.focus() != before {
            self.tell_focus();
        }
        if let Some(event) = self.screen.pressed() {
            self.drawn(event);
        }
        // As does the host, whether or not the page has its focus already.
        if wants_focus {
            self.step(page::Event::HostFocus(true));
        }
    }

    /// Presses a key while the page's focus is beside the drawn page. False: the page is left with it.
    pub fn press_beside(&mut self, key: Action) -> bool {
        assert!(self.page.is_beside());
        self.take(|page| page.key_beside(key))
    }

    /// The viewer goes up from the top of what is drawn, or back. False: that leaves the page.
    pub fn go_on(&mut self, key: Action) -> bool {
        assert!(!self.page.is_beside());
        self.take(|page| page.leave(key))
    }

    /// Back on a page that takes it wherever focus is.
    pub fn press_back(&mut self) {
        assert!(self.page.takes_back());
        assert!(self.take(|page| page.key_beside(Action::Back)));
    }

    /// False: the page does nothing.
    pub fn take(&mut self, change: impl FnOnce(&mut P) -> Option<Vec<Step<P>>>) -> bool {
        let mut is_taken = false;
        self.update(|page| {
            let steps = change(page);
            is_taken = steps.is_some();
            steps.unwrap_or_default()
        });
        is_taken
    }

    /// The viewer types: this is in the field now.
    pub fn type_in(&mut self, text: &str) {
        let id = self.typing.clone().expect("a field has the typing");
        let mut fields = self.fields.iter_mut();
        let (field, old) = fields.find(|(field, _)| field.spec.id == id).unwrap();
        assert!(field.spec.enabled);
        text.clone_into(old);
        let text = text.to_owned();
        self.step(page::Event::Field(Notice::Text { id, text }));
    }

    /// What is in this field.
    pub fn field_text(&self, id: &str) -> &str {
        let mut fields = self.fields.iter();
        &fields.find(|(field, _)| field.spec.id == id).expect(id).1
    }

    fn change_fields(&mut self, change: Change) {
        match change {
            Change::Define(fields) => {
                let texts = std::mem::take(&mut self.fields);
                let text = |id: &str| {
                    let old = texts.iter().find(|(field, _)| field.spec.id == id);
                    old.map(|(_, text)| text.clone()).unwrap_or_default()
                };
                let fields = fields.into_iter();
                self.fields = fields
                    .map(|field| (field.clone(), text(&field.spec.id)))
                    .collect();
            }
            Change::Text { id, text } => {
                let mut fields = self.fields.iter_mut();
                fields.find(|(field, _)| field.spec.id == id).expect(&id).1 = text.0;
            }
            Change::Focus(id) => {
                let is_there = |id: &String| self.fields.iter().any(|(f, _)| f.spec.id == *id);
                assert!(id.as_ref().is_none_or(is_there));
                self.typing = id;
                self.is_keyboard_up = false;
            }
            Change::Keyboard(shown) => {
                assert!(!shown || self.typing.is_some());
                self.is_keyboard_up = shown;
            }
        }
    }

    /// The answers come after all steps, first those that the session has already.
    fn carry_out(&mut self, steps: Vec<Step<P>>) {
        let mut known = Vec::new();
        let mut asked = 0;
        for step in steps {
            match step {
                page::Step::Draw(draw) => self.screen.draw(draw),
                page::Step::Ask(Request::Names { names, append, .. }) => {
                    let shown = self.screen.names();
                    assert!(append || names.len() == shown.len());
                    assert_eq!(
                        shown[shown.len() - names.len()..],
                        names.iter().collect::<Vec<_>>()
                    );
                }
                page::Step::Ask(Request::Focused { index, name }) => {
                    self.said.push((index, name));
                    self.in_row = None;
                }
                page::Step::Ask(Request::FocusedCard {
                    place,
                    name,
                    in_row,
                }) => {
                    self.said.push((Some(place), name));
                    self.in_row = Some(in_row);
                }
                page::Step::Ask(request) => self.asked.push(request),
                page::Step::Wait {
                    timer,
                    ticket,
                    after,
                } => {
                    self.last_wait = after;
                    self.waits.retain(|(waiting, _)| *waiting != timer);
                    self.waits.push((timer, ticket));
                }
                page::Step::Pictures(_) => {}
                page::Step::Fields(change) => self.change_fields(change),
                page::Step::ReadAhead(title) => self.read_ahead.push(title),
                page::Step::Follow(profile) => {
                    assert!(self.follows.replace(profile).is_none());
                }
                page::Step::End(group) => {
                    self.waiting.retain(|call| call.group() != Some(group));
                }
                page::Step::Call(call) => match self.at_hand(&call) {
                    Some(answer) => known.push((call, Ok(answer))),
                    None => {
                        let write = call.begin_write(&self.memory.titles);
                        self.writes.extend(write.map(|write| (call.name(), write)));
                        self.waiting.push(call);
                        asked += 1;
                    }
                },
            }
        }
        for (call, answer) in known {
            self.step(page::Event::Answered { call, answer });
        }
        // A step that ends a call may have ended one of these.
        for _ in 0..asked {
            if !self.is_slow && !self.waiting.is_empty() {
                self.answer();
            }
        }
    }

    fn at_hand(&self, call: &P::Call) -> Option<<P::Call as Call>::Answer> {
        let stop = Stop::default();
        call.may_be_at_hand()
            .then(|| call.at_hand(self.api(&stop), &self.memory))?
    }

    fn api<'a>(&'a self, stop: &'a Stop) -> Api<'a> {
        Api {
            server: &self.server.base,
            headers: &self.headers,
            stop,
        }
    }

    /// The server answers what it was asked first.
    pub fn answer(&mut self) {
        self.answer_at(0);
    }

    /// The server answers this one of the calls it has.
    pub fn answer_at(&mut self, index: usize) {
        let call = self.waiting.remove(index);
        let stop = Stop::default();
        call.prepare(&self.memory);
        let answer = call.make(self.api(&stop), &self.memory);
        self.end_write(&call);
        self.step(page::Event::Answered { call, answer });
    }

    /// It is over before the page hears of it.
    fn end_write(&mut self, call: &P::Call) {
        let mut writes = self.writes.iter();
        if let Some(index) = writes.position(|(name, _)| *name == call.name()) {
            drop(self.writes.remove(index));
        }
    }

    /// The first call gets no answer.
    pub fn fail(&mut self, error: ApiError) {
        self.fail_at(0, error);
    }

    /// This one of the calls gets no answer.
    pub fn fail_at(&mut self, index: usize, error: ApiError) {
        let call = self.waiting.remove(index);
        self.end_write(&call);
        let answer = Err(error);
        self.step(page::Event::Answered { call, answer });
    }

    /// The time the page waits for is over: that of the timer it started last.
    pub fn time_up(&mut self) {
        let (timer, ticket) = self.waits.pop().expect("the page waits");
        self.step(page::Event::TimeUp { timer, ticket });
    }

    /// As [`Self::time_up`], for this timer of several.
    pub fn time_up_of(&mut self, timer: u8) {
        let mut waits = self.waits.iter();
        let index = waits.position(|(waiting, _)| *waiting == timer);
        let (timer, ticket) = self.waits.remove(index.expect("the timer runs"));
        self.step(page::Event::TimeUp { timer, ticket });
    }

    /// Something changed on another device.
    pub fn outdated(&mut self) {
        assert!(self.follows.is_some());
        self.step(page::Event::Outdated);
    }

    pub fn tell_focus(&mut self) {
        if let Some(told) = self.screen.focus_told() {
            self.drawn(told);
        }
    }

    /// The viewer or the drawn page did something.
    pub fn drawn(&mut self, event: P::Drawn) {
        let place = self.screen.place();
        self.step(page::Event::Drawn { event, place });
    }

    /// The card with focus keeps it for a moment: the title that is read ahead.
    pub fn rested(&mut self) -> Option<TitleArguments> {
        self.read_ahead.clear();
        if self.waits.is_empty() {
            return None;
        }
        self.time_up();
        self.read_ahead.pop()
    }

    pub fn told(&mut self, told: Told) {
        self.step(page::Event::Told(told));
    }

    /// The viewer answers the open question: it had focus, and the page gets it back before it hears the answer.
    pub fn answer_question(&mut self, answer: Told) {
        let last = self.asked.last();
        let is_open = matches!(
            last,
            Some(Request::Question { .. } | Request::Offer { .. } | Request::Consent { .. })
        );
        assert!(is_open, "{:?}", self.asked);
        self.step(page::Event::HostFocus(false));
        self.step(page::Event::HostFocus(true));
        self.told(answer);
    }

    /// The menu as the host shows it.
    pub fn menu(&self) -> Option<Menu> {
        let mut shown = None;
        for request in &self.asked {
            match request {
                Request::ShowMenu(menu) => shown = Some(menu.clone()),
                Request::UpdateMenu { rows } => {
                    let menu: &mut Menu = shown.as_mut().expect("a menu is open");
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
    pub fn choose(&mut self, title: &str) {
        let menu = self.menu().expect("a menu is open");
        let row = menu
            .rows
            .iter()
            .position(|row| row.title == title)
            .expect(title);
        self.told(Told::MenuChosen { row });
    }

    /// The requests so far: their addresses, or the bodies of those that had one.
    pub fn requests(&self) -> Vec<String> {
        let requests = self.server.requests().into_iter();
        let text = requests.map(|request| match request.body.is_empty() {
            true => request.target,
            false => String::from_utf8(request.body).unwrap(),
        });
        text.collect()
    }
}

/// The same with what Settings gets of this Xbox.
pub fn settings_attach() -> Attach {
    Attach {
        on_this_xbox: Some(crate::host::OnThisXbox::default()),
        ..attach()
    }
}
