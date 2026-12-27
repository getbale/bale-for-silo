//! Runs a page with a grid of cards against a server, with a stand-in for the drawn page that holds what is on screen.

use std::sync::{Arc, Mutex, MutexGuard};

use bale_core::api::{Api, ApiError, Stop};
use bale_core::test_http::{Reply, TestServer};
use serde_json::json;
use ui::grid_content::{self, Header, Item, More, Person, PersonItem, State};

use crate::card_grid::Draw;
use crate::host::{Attach, Menu, Request, Told};
use crate::page::{self, Call, Page};

/// What the server has.
pub trait Library: Send + 'static {
    fn answer(&self, target: &str, body: &[u8]) -> Reply;
}

/// What has focus on the drawn page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    Nothing,
    Card(usize),
    Pill(usize),
    Button,
}

pub struct Screen {
    pub items: Vec<Item>,
    pub header: Header,
    pub person: Option<Person>,
    pub people: Vec<PersonItem>,
    pub state: State,
    pub action: Option<&'static str>,
    pub more: More,
    pub focus: Focus,
    /// The line the card with focus was put on.
    pub line: usize,
    /// How often the cards were replaced.
    pub drawings: usize,
}

type Event<P> = page::Event<grid_content::Event, <P as Page>::Call>;
type Step<P> = page::Step<Draw, <P as Page>::Call>;

pub struct Visit<P: Page, L> {
    pub page: P,
    pub server: TestServer,
    pub library: Arc<Mutex<L>>,
    pub screen: Screen,
    /// What the page asked the host for, without the names for the screen reader.
    pub asked: Vec<Request>,
    /// Calls the server has not answered yet: only with `is_slow`.
    pub waiting: Vec<P::Call>,
    pub is_slow: bool,
    /// The last thing to wait for: its timer and ticket.
    pub wait: Option<(u8, u64)>,
}

pub fn attach() -> Attach {
    serde_json::from_value(
        json!({ "current": true, "badges": null, "ratings": ["imdb"], "today": "2026-12-26",
        "audiobooks": true }),
    )
    .unwrap()
}

impl<P: Page<Drawn = grid_content::Event, Draw = Draw>, L: Library> Visit<P, L> {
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
            screen: Screen::new(),
            asked: Vec::new(),
            waiting: Vec::new(),
            is_slow: false,
            wait: None,
        }
    }

    pub fn library(&self) -> MutexGuard<'_, L> {
        self.library.lock().unwrap()
    }

    pub fn enter(&mut self) {
        self.enter_as(attach());
    }

    pub fn enter_as(&mut self, attach: Attach) {
        self.screen = Screen::new();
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
        self.wait = None;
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
        let before = self.screen.focus;
        let steps = self.page.step(event);
        self.carry_out(steps);
        // The drawn page posts its events: they come after everything the page did in that step.
        if self.screen.focus != before {
            self.tell_focus();
        }
    }

    fn carry_out(&mut self, steps: Vec<Step<P>>) {
        for step in steps {
            match step {
                page::Step::Draw(draw) => self.screen.draw(draw),
                page::Step::Ask(Request::Names { names, append }) => {
                    let shown = self.screen.items.iter().map(|item| &item.name);
                    let shown: Vec<_> = shown.collect();
                    assert!(append || names.len() == shown.len());
                    assert_eq!(
                        shown[shown.len() - names.len()..],
                        names.iter().collect::<Vec<_>>()
                    );
                }
                page::Step::Ask(Request::Focused { .. }) => {}
                page::Step::Ask(request) => self.asked.push(request),
                page::Step::Wait { timer, ticket, .. } => self.wait = Some((timer, ticket)),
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
        let call = self.waiting.remove(0);
        let stop = Stop::default();
        let answer = call.make(Api {
            server: &self.server.base,
            headers: &[],
            stop: &stop,
        });
        self.step(page::Event::Answered { call, answer });
    }

    /// The first call gets no answer.
    pub fn fail(&mut self, error: ApiError) {
        let call = self.waiting.remove(0);
        let answer = Err(error);
        self.step(page::Event::Answered { call, answer });
    }

    /// The time the page waits for is over.
    pub fn time_up(&mut self) {
        let (timer, ticket) = self.wait.take().expect("the page waits");
        self.step(page::Event::TimeUp { timer, ticket });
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
    pub fn drawn(&mut self, event: grid_content::Event) {
        let place = self.screen.line;
        self.step(page::Event::Drawn { event, place });
    }

    pub fn focus_card(&mut self, index: usize, line: usize) {
        self.screen.focus = Focus::Card(index);
        self.screen.line = line;
        self.tell_focus();
    }

    /// Presses the card, and gives the last thing the page asked the host for.
    pub fn activate(&mut self, index: usize) -> Option<Request> {
        self.asked.clear();
        let id = self.screen.items[index].id.clone();
        self.drawn(grid_content::Event::Activate { index, id });
        self.asked.pop()
    }

    /// The card with focus keeps it for a moment.
    pub fn rested(&mut self) -> Option<Request> {
        self.asked.clear();
        self.wait?;
        self.time_up();
        self.asked.pop()
    }

    /// What the page says in place of the cards.
    pub fn heading(&self) -> &str {
        match &self.screen.state {
            State::Empty { heading, .. } => heading,
            State::Error { message } => message,
            state => panic!("{state:?}"),
        }
    }

    pub fn near_end(&mut self) {
        let index = self.screen.items.len() - 1;
        self.drawn(grid_content::Event::NearEnd {
            index,
            last_visible: None,
        });
    }

    /// Focus goes to the pill with this name's start, and presses it.
    pub fn press(&mut self, pill: &str) {
        let mut controls = self.screen.header.controls.iter();
        let index = controls
            .position(|control| control.label.starts_with(pill))
            .expect(pill);
        self.screen.focus = Focus::Pill(index);
        self.tell_focus();
        self.drawn(grid_content::Event::Control { index });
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

    pub fn titles(&self) -> String {
        self.screen
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect()
    }

    pub fn pills(&self) -> Vec<&str> {
        let controls = self.screen.header.controls.iter();
        controls.map(|control| control.label.as_str()).collect()
    }

    /// The pill with focus.
    pub fn pill(&self) -> Option<&str> {
        match self.screen.focus {
            Focus::Pill(index) => Some(self.pills()[index]),
            _ => None,
        }
    }

    pub fn count(&self) -> Option<&str> {
        self.screen.header.count.as_deref()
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

impl Screen {
    /// A page that was just made: its skeleton.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            header: Header::default(),
            person: None,
            people: Vec::new(),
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
            Draw::Person(person) => self.person = Some(person),
            Draw::People(people) => self.people = people,
            Draw::FocusPerson(index) => assert!(index < self.people.len()),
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
