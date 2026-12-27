//! The drawn Customize Home, with the focus model it has on the screen.

use ui::home_sections::{At, Move, Sections};
use ui::home_sections_content::{Content, Event, Mode};
use ui::input::Action;

use super::{Library, Screen, Visit};
use crate::home_sections_page::Draw;
use crate::page::Page;

/// The tops of the cards that a test sees: 100 epx apart.
const PITCH: f32 = 100.0;

pub struct SectionsScreen {
    pub content: Content,
    model: Sections,
    /// How often the page put focus somewhere: the drawn page tells it each time.
    focused: usize,
}

impl SectionsScreen {
    pub fn at(&self) -> At {
        self.model.at()
    }

    /// The names of the cards.
    pub fn rows(&self) -> Vec<&str> {
        let rows = self.content.rows.iter();
        rows.map(|row| row.name.as_str()).collect()
    }

    /// What has focus, as a screen reader says it.
    pub fn focus_name(&self) -> &str {
        match self.at() {
            At::Pill(pill) => self.content.pills.get(pill).map_or("", |pill| pill),
            At::Row(row) => &self.content.rows[row].label,
        }
    }

    /// Keys wait while something else is over the page or on its way; only the pills take them while the rows load.
    fn takes(&self, action: Action) -> bool {
        match self.content.mode {
            Mode::Busy | Mode::Panel => action == Action::Back,
            Mode::Loading => action == Action::Back || matches!(self.at(), At::Pill(_)),
            Mode::Rest | Mode::Grabbed => true,
        }
    }

    fn update(&mut self) {
        let is_grabbed = self.content.mode == Mode::Grabbed;
        self.model.set(self.content.rows.len(), is_grabbed);
    }
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, SectionsScreen, L> {
    pub fn key(&mut self, action: Action) {
        if !self.screen.takes(action) {
            return;
        }
        let event = match self.screen.model.apply(action) {
            Move::Moved => return self.tell_focus(),
            Move::Pill(pill) => Event::Pill(pill),
            Move::Select(row) => Event::Select(row, row as f32 * PITCH),
            Move::Options(row) => Event::Options(row, row as f32 * PITCH),
            Move::Step(by) => Event::Step(by),
            Move::Back => Event::Back,
            Move::Nothing | Move::LeaveUp => return,
        };
        self.drawn(event);
    }

    pub fn keys(&mut self, actions: &[Action]) {
        for action in actions {
            self.key(*action);
        }
    }

    /// The viewer goes to this row, and selects it or opens its options.
    pub fn on_row(&mut self, name: &str, action: Action) {
        let row = self.screen.rows().iter().position(|row| *row == name);
        self.screen.model.focus(At::Row(row.expect(name)));
        self.tell_focus();
        self.key(action);
    }

    pub fn press(&mut self, pill: &str) {
        let pills = &self.screen.content.pills;
        let pill = pills.iter().position(|label| label == pill);
        self.screen.model.focus(At::Pill(pill.unwrap()));
        self.tell_focus();
        self.key(Action::Select);
    }
}

impl Screen for SectionsScreen {
    type Draw = Draw;
    type Told = Event;
    /// The place, and what a screen reader says of it: another value is told as well.
    type Focus = (At, String, usize);

    fn new() -> Self {
        Self {
            content: Content::default(),
            model: Sections::default(),
            focused: 0,
        }
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Content(content) => {
                assert_ne!(content, self.content, "drawn again for nothing");
                self.content = content;
                self.update();
            }
            Draw::Focus(at) => {
                self.model.focus(at);
                assert_eq!(self.model.at(), at, "there is no such place");
                self.update();
                self.focused += 1;
            }
        }
    }

    fn focus(&self) -> Self::Focus {
        (self.at(), self.focus_name().to_owned(), self.focused)
    }

    fn focus_told(&self) -> Option<Event> {
        let (kind, index) = match self.at() {
            At::Pill(pill) => (0, pill),
            At::Row(row) => (1, row),
        };
        let index = i32::try_from(index).unwrap();
        Some(Event::Focus(kind, index, self.focus_name().to_owned()))
    }
}
