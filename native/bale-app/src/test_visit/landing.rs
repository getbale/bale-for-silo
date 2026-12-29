//! The drawn page with rows of cards under a hero.

use ui::card_press::CardPress;
use ui::landing_content::{Event, Row, State};

use super::{Library, Screen, Visit};
use crate::landing_cards::{Draw, HeroUpdate};
use crate::page::Page;

/// What has focus on the drawn page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    Nothing,
    /// The row and the column.
    Card(usize, usize),
    Button,
}

pub struct LandingScreen {
    pub rows: Vec<Row>,
    pub state: State,
    /// The card with focus, or the one it comes to with the rows.
    at: (usize, usize),
    /// The slot in its row that the card with focus is in.
    slot: usize,
    /// The heroes that came later than their cards.
    pub heroes: Vec<HeroUpdate>,
    times_cards: bool,
    is_pressed: bool,
    /// How often the rows were replaced, and how often the drawn page had to say again what has focus.
    pub drawings: usize,
    tells: usize,
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, LandingScreen, L> {
    /// The viewer moves to a card, which comes to rest in `slot`.
    pub fn focus_card(&mut self, row: usize, column: usize, slot: usize) {
        assert!(column < self.screen.rows[row].cards.len());
        self.screen.at = (row, column);
        self.screen.slot = slot;
        self.tell_focus();
    }

    /// A short press.
    pub fn select(&mut self) {
        self.press_card(CardPress::Down);
        self.press_card(CardPress::Up);
    }

    pub fn button(&mut self) {
        assert_eq!(self.on(), Focus::Button);
        self.drawn(Event::Button);
    }

    /// Focus has rested, and the hero shows the card.
    pub fn show_hero(&mut self) {
        let (row, column) = self.screen.at;
        let id = self.screen.rows[row].cards[column].id.clone();
        self.drawn(Event::Hero { row, column, id });
    }

    pub fn on(&self) -> Focus {
        self.screen.focus().0
    }

    /// The name of the card with focus.
    pub fn card(&self) -> &str {
        let Focus::Card(row, column) = self.on() else {
            panic!("{:?}", self.on());
        };
        &self.screen.rows[row].cards[column].name
    }

    /// The rows' titles, each with its cards' ids.
    pub fn rows(&self) -> Vec<(&str, Vec<&str>)> {
        let rows = self.screen.rows.iter();
        let with_ids = rows.map(|row| {
            let ids = row.cards.iter().map(|card| card.id.as_str());
            (row.title.as_str(), ids.collect())
        });
        with_ids.collect()
    }
}

impl Screen for LandingScreen {
    type Draw = Draw;
    type Told = Event;
    /// With how often the drawn page had to say it again.
    type Focus = (Focus, usize);

    /// Its skeleton.
    fn new() -> Self {
        Self {
            rows: Vec::new(),
            state: State::Loading,
            at: (0, 0),
            slot: 0,
            heroes: Vec::new(),
            times_cards: false,
            is_pressed: false,
            drawings: 0,
            tells: 0,
        }
    }

    fn focus(&self) -> (Focus, usize) {
        let focus = match &self.state {
            State::Content if !self.rows.is_empty() => Focus::Card(self.at.0, self.at.1),
            State::Error { .. }
            | State::Empty {
                button: Some(_), ..
            } => Focus::Button,
            _ => Focus::Nothing,
        };
        (focus, self.tells)
    }

    fn focus_told(&self) -> Option<Event> {
        Some(match self.focus().0 {
            Focus::Nothing => return None,
            Focus::Card(row, column) => Event::Focus {
                row: Some(row),
                column,
                name: self.rows[row].cards[column].name.clone(),
                in_row: Some(self.rows[row].in_row(column)),
            },
            Focus::Button => Event::Focus {
                row: None,
                column: 0,
                name: "Retry".to_owned(),
                in_row: None,
            },
        })
    }

    fn place(&self) -> usize {
        self.slot
    }

    fn times_cards(&self) -> bool {
        self.times_cards
    }

    fn pressed(&mut self) -> Option<Event> {
        let Focus::Card(row, column) = self.focus().0 else {
            return None;
        };
        let id = self.rows[row].cards[column].id.clone();
        std::mem::take(&mut self.is_pressed).then_some(Event::Activate { row, column, id })
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Rows { rows, focus, .. } => {
                let (row, column) = focus.unwrap_or((0, rows[0].column));
                assert!(column < rows[row].cards.len());
                self.slot = rows[row].slot;
                self.rows = rows;
                self.at = (row, column);
                self.drawings += 1;
                self.tells += 1;
            }
            Draw::State(state) => {
                if state != self.state {
                    self.tells += 1;
                }
                self.state = state;
            }
            Draw::Hero(hero) => {
                let mut cards = self.rows.iter().flat_map(|row| &row.cards);
                assert!(cards.any(|card| card.id == hero.id));
                self.heroes.push(hero);
            }
            Draw::FocusCard { row, column } => {
                assert!(column < self.rows[row].cards.len());
                self.at = (row, column);
            }
            Draw::TimeCards => self.times_cards = true,
            Draw::PressCard => self.is_pressed = true,
        }
    }
}
