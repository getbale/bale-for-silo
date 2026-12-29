//! The drawn page with a grid of cards.

use ui::grid_content::{Event, Header, Item, More, Person, PersonItem, State};

use super::{Library, Screen, Visit};
use crate::card_grid::Draw;
use crate::host::Request;
use crate::page::Page;

/// What has focus on the drawn page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    Nothing,
    Card(usize),
    Pill(usize),
    Person(usize),
    /// A title of the rail to request.
    Request(usize),
    Button,
}

/// The drawn page with a grid of cards.
pub struct GridScreen {
    pub items: Vec<Item>,
    pub header: Header,
    pub person: Option<Person>,
    pub people: Vec<PersonItem>,
    /// The rail of titles to request.
    pub requests: Vec<Item>,
    pub state: State,
    pub action: Option<&'static str>,
    pub more: More,
    pub focus: Focus,
    /// Focus is on a pill only because nothing else could take it.
    is_forced: bool,
    times_cards: bool,
    is_pressed: bool,
    /// The line the card with focus was put on, or the slot of the rail.
    pub line: usize,
    /// How often the cards were replaced.
    pub drawings: usize,
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, GridScreen, L> {
    pub fn focus_card(&mut self, index: usize, line: usize) {
        self.screen.focus = Focus::Card(index);
        self.screen.line = line;
        self.tell_focus();
    }

    /// Presses the card, and gives the last thing the page asked the host for.
    pub fn activate(&mut self, index: usize) -> Option<Request> {
        self.asked.clear();
        let id = self.screen.items[index].id.clone();
        self.drawn(Event::Activate { index, id });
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
        self.drawn(Event::NearEnd {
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
        self.drawn(Event::Control { index });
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
}

impl Screen for GridScreen {
    type Draw = Draw;
    type Told = Event;
    type Focus = Focus;

    /// Its skeleton.
    fn new() -> Self {
        Self {
            items: Vec::new(),
            header: Header::default(),
            person: None,
            people: Vec::new(),
            requests: Vec::new(),
            state: State::Loading,
            action: None,
            more: More::Idle,
            focus: Focus::Nothing,
            is_forced: false,
            times_cards: false,
            is_pressed: false,
            line: 0,
            drawings: 0,
        }
    }

    fn focus(&self) -> Focus {
        self.focus
    }

    fn focus_told(&self) -> Option<Event> {
        Some(match self.focus {
            Focus::Nothing => return None,
            Focus::Card(index) => Event::Focus {
                index: Some(index),
                last_visible: None,
                name: self.items[index].name.clone(),
            },
            Focus::Pill(index) => Event::ControlFocus {
                index,
                name: self.header.controls[index].name.clone(),
            },
            Focus::Person(index) => Event::PersonFocus {
                index,
                name: self.people[index].name.clone(),
            },
            Focus::Request(index) => Event::RequestFocus {
                index,
                name: self.requests[index].name.clone(),
            },
            Focus::Button => Event::Focus {
                index: None,
                last_visible: None,
                name: "Retry".to_owned(),
            },
        })
    }

    fn place(&self) -> usize {
        self.line
    }

    fn names(&self) -> Vec<&str> {
        self.items.iter().map(|item| item.name.as_str()).collect()
    }

    fn times_cards(&self) -> bool {
        self.times_cards
    }

    fn pressed(&mut self) -> Option<Event> {
        let Focus::Card(index) = self.focus else {
            return None;
        };
        let id = self.items[index].id.clone();
        std::mem::take(&mut self.is_pressed).then_some(Event::Activate { index, id })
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
                let chosen = !std::mem::take(&mut self.is_forced);
                self.focus = match (&self.state, self.focus) {
                    (_, Focus::Person(person)) => Focus::Person(person),
                    (_, Focus::Request(title)) => Focus::Request(title),
                    (State::Content | State::Error { .. }, Focus::Pill(pill)) if chosen => {
                        Focus::Pill(pill)
                    }
                    (State::Content, _) if self.items.is_empty() => Focus::Nothing,
                    (State::Content, Focus::Card(card)) => Focus::Card(card),
                    (State::Content, _) => Focus::Card(0),
                    (State::Error { .. }, _) => Focus::Button,
                    // Nothing else can take it.
                    _ if self.header.controls.is_empty() => Focus::Nothing,
                    (_, Focus::Pill(pill)) => {
                        self.is_forced = !chosen;
                        Focus::Pill(pill)
                    }
                    _ => {
                        self.is_forced = true;
                        Focus::Pill(0)
                    }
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
            Draw::People(people) => {
                if let Focus::Person(_) = self.focus
                    && people.is_empty()
                {
                    let controls = &self.header.controls;
                    let chosen = controls.iter().position(|control| control.active);
                    self.focus = Focus::Pill(chosen.unwrap());
                }
                self.people = people;
            }
            Draw::Requests(titles) => {
                if let Focus::Request(_) = self.focus
                    && titles.is_empty()
                {
                    self.focus = Focus::Nothing;
                }
                self.requests = titles;
            }
            Draw::FocusRequest { index, slot } => {
                assert!(index < self.requests.len());
                self.focus = Focus::Request(index);
                self.line = slot;
            }
            Draw::FocusPerson(index) => {
                assert!(index < self.people.len());
                self.focus = Focus::Person(index);
            }
            Draw::FocusBody => {
                self.focus = match &self.state {
                    State::Content if !self.items.is_empty() => Focus::Card(0),
                    State::Error { .. } => Focus::Button,
                    _ => return,
                }
            }
            Draw::TimeCards => self.times_cards = true,
            Draw::PressCard => self.is_pressed = true,
            Draw::FocusItem(index) => {
                assert!(index < self.items.len());
                self.focus = Focus::Card(index);
            }
            Draw::FocusControl(index) => {
                assert!(index < self.header.controls.len());
                self.focus = Focus::Pill(index);
                self.is_forced = false;
            }
        }
    }
}
