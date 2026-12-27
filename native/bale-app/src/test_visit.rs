//! Runs a page against a server, with a stand-in for the drawn page that holds what is on screen.

pub mod calendar;
pub mod grid;

use std::sync::{Arc, Mutex, MutexGuard};

use bale_core::api::{Api, ApiError};
use bale_core::session_memory::Memory;
use bale_core::test_http::{Reply, TestServer};
use serde_json::json;

use crate::host::{Attach, Menu, Request, Told};
use crate::page::{self, Call, Page};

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
    /// Calls the server has not answered yet: only with `is_slow`.
    pub waiting: Vec<P::Call>,
    pub is_slow: bool,
    /// What the page waits for: timers with their tickets, the last one that was started at the end.
    pub waits: Vec<(u8, u64)>,
    /// What a screen reader was told of the focus.
    pub said: Vec<(Option<usize>, String)>,
}

pub fn attach() -> Attach {
    serde_json::from_value(
        json!({ "current": true, "badges": null, "ratings": ["imdb"], "today": "2026-12-26",
        "audiobooks": true, "local_time": null, "artwork": null }),
    )
    .unwrap()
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
            waiting: Vec::new(),
            is_slow: false,
            waits: Vec::new(),
            said: Vec::new(),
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

    /// Off the screen, and back once whatever was changed meanwhile is saved.
    pub fn come_back(&mut self) {
        self.leave();
        self.enter();
        self.settle();
    }

    /// The page is off the screen, and what it asked for in this visit has no answer any more.
    pub fn leave(&mut self) {
        self.step(page::Event::Close);
        self.waiting.retain(Call::outlives_the_visit);
        self.waits.clear();
    }

    /// The flags that were set on a title's page are saved.
    pub fn settle(&mut self) {
        let ticket = self.asked.iter().rev().find_map(|request| match request {
            Request::WaitForWrites { ticket } => Some(*ticket),
            _ => None,
        });
        if let Some(ticket) = ticket {
            self.told(Told::WritesSettled { ticket });
        }
    }

    pub fn step(&mut self, event: Event<P>) {
        let before = self.screen.focus();
        let steps = self.page.step(event);
        self.carry_out(steps);
        // The drawn page posts its events: they come after everything the page did in that step.
        if self.screen.focus() != before {
            self.tell_focus();
        }
    }

    fn carry_out(&mut self, steps: Vec<Step<P>>) {
        for step in steps {
            match step {
                page::Step::Draw(draw) => self.screen.draw(draw),
                page::Step::Ask(Request::Names { names, append }) => {
                    let shown = self.screen.names();
                    assert!(append || names.len() == shown.len());
                    assert_eq!(
                        shown[shown.len() - names.len()..],
                        names.iter().collect::<Vec<_>>()
                    );
                }
                page::Step::Ask(Request::Focused { index, name }) => self.said.push((index, name)),
                page::Step::Ask(request) => self.asked.push(request),
                page::Step::Wait { timer, ticket, .. } => {
                    self.waits.retain(|(waiting, _)| *waiting != timer);
                    self.waits.push((timer, ticket));
                }
                page::Step::Pictures(_) => {}
                page::Step::Call(call) => {
                    self.waiting.push(call);
                    if !self.is_slow {
                        self.answer();
                    }
                }
            }
        }
    }

    /// The server answers what it was asked first.
    pub fn answer(&mut self) {
        self.answer_at(0);
    }

    /// The server answers this one of the calls it has.
    pub fn answer_at(&mut self, index: usize) {
        let call = self.waiting.remove(index);
        let stop = call.stop().cloned().unwrap_or_default();
        let api = Api {
            server: &self.server.base,
            headers: &[],
            stop: &stop,
        };
        let answer = call.make(api, &self.memory);
        self.step(page::Event::Answered { call, answer });
    }

    /// The first call gets no answer.
    pub fn fail(&mut self, error: ApiError) {
        let call = self.waiting.remove(0);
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

    /// The card with focus keeps it for a moment.
    pub fn rested(&mut self) -> Option<Request> {
        self.asked.clear();
        if self.waits.is_empty() {
            return None;
        }
        self.time_up();
        self.asked.pop()
    }

    pub fn told(&mut self, told: Told) {
        self.step(page::Event::Told(told));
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
