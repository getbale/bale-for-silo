//! The drawn Calendar.

use ui::calendar::{At, release_index};
use ui::calendar_content::{Body, Content, DayContent, Event, Picker, PickerInput};
use ui::input::Action;

use super::{Library, Screen, Visit};
use crate::calendar_page::Draw;
use crate::host::Request;
use crate::page::Page;

/// The strip's middle slot.
const CENTER: usize = 3;

pub struct CalendarScreen {
    pub header: Content,
    pub day: DayContent,
    pub picker: Option<Picker>,
    pub at: At,
    /// The card with focus, while focus is on the day.
    pub card: usize,
    /// How far the strip slid, each time it did.
    pub slides: Vec<i32>,
    /// How often the page put focus somewhere: the drawn page tells it each time.
    focused: usize,
    times_cards: bool,
    is_pressed: bool,
}

impl CalendarScreen {
    /// The ids of the cards, and nothing in place of them.
    pub fn cards(&self) -> Vec<&str> {
        match &self.day.body {
            Body::Cards(cards) => cards.iter().map(|card| card.id.as_str()).collect(),
            _ => Vec::new(),
        }
    }

    /// The selected day, as a screen reader says it.
    pub fn selected(&self) -> &str {
        &self.header.days[CENTER].name
    }

    /// The numbers of the strip's days that have releases.
    pub fn marked(&self) -> Vec<&str> {
        let days = self.header.days.iter().filter(|day| day.release);
        days.map(|day| day.number.as_str()).collect()
    }

    /// What has focus, as a screen reader says it.
    pub fn focus_name(&self) -> &str {
        match (self.at, &self.day.body) {
            (At::Month, _) => &self.header.month,
            (At::Filter, _) => &self.header.filter,
            (At::Strip, _) => self.selected(),
            (At::Grid, Body::Cards(cards)) => &cards[self.card].name,
            (At::Grid, Body::Error(_, retry)) => retry,
            (At::Grid, body) => panic!("focus on {body:?}"),
        }
    }

    fn is_focusable(&self) -> bool {
        match &self.day.body {
            Body::Cards(cards) => !cards.is_empty(),
            Body::Error(..) => true,
            Body::Loading | Body::Empty(..) => false,
        }
    }

    fn set_day(&mut self, day: DayContent) {
        let before = std::mem::replace(&mut self.day, day);
        if let (Body::Cards(old), Body::Cards(new)) = (&before.body, &self.day.body) {
            let ids = new.iter().map(|card| card.id.as_str());
            let id = old.get(self.card).map(|card| card.id.as_str());
            self.card = match before.key == self.day.key {
                true => release_index(self.card, id, ids).min(new.len().saturating_sub(1)),
                false => 0,
            };
        }
        if self.at == At::Grid && !self.is_focusable() {
            self.at = At::Strip;
        }
    }

    fn set_focus(&mut self, at: At, card: usize) {
        if at == At::Grid {
            if !self.is_focusable() {
                return;
            }
            self.card = card;
        }
        self.at = at;
        self.focused += 1;
    }
}

impl Screen for CalendarScreen {
    type Draw = Draw;
    type Told = Event;
    type Focus = (At, usize, usize);

    fn new() -> Self {
        Self {
            header: Content::default(),
            day: DayContent::default(),
            picker: None,
            at: At::Strip,
            card: 0,
            slides: Vec::new(),
            focused: 0,
            times_cards: false,
            is_pressed: false,
        }
    }

    fn times_cards(&self) -> bool {
        self.times_cards
    }

    fn pressed(&mut self) -> Option<Event> {
        if self.at != At::Grid || !std::mem::take(&mut self.is_pressed) {
            return None;
        }
        let id = self.cards().get(self.card)?.to_string();
        Some(Event::Open(self.card, id))
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Header { content, slide } => {
                self.header = content;
                if slide != 0 {
                    self.slides.push(slide);
                }
            }
            Draw::Day(day) => self.set_day(day),
            Draw::Picker(picker) => self.picker = picker.map(|picker| *picker),
            Draw::TimeCards => self.times_cards = true,
            Draw::PressCard => self.is_pressed = true,
            Draw::Focus(at, card) => self.set_focus(at, card),
        }
    }

    fn focus(&self) -> Self::Focus {
        (self.at, self.card, self.focused)
    }

    fn focus_told(&self) -> Option<Event> {
        let has_card = self.at == At::Grid && !self.cards().is_empty();
        let index = if has_card { self.card as i32 } else { -1 };
        Some(Event::Focus(self.at, index, self.focus_name().to_owned()))
    }
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, CalendarScreen, L> {
    /// Left and Right on the strip, LB and RB: 1 or 7 days, either way.
    pub fn turn(&mut self, days: i32) {
        self.drawn(Event::Step(days));
    }

    /// Focus moves on the drawn page.
    pub fn go_to(&mut self, at: At, card: usize) {
        self.screen.set_focus(at, card);
        self.tell_focus();
    }

    /// Selects a button of the header.
    pub fn press_button(&mut self, at: At) {
        self.go_to(at, 0);
        self.drawn(Event::Chosen(at, [600.0, 71.0, 80.0, 28.0]));
    }

    /// Selects the card, and gives the last thing the page asked the host for.
    pub fn open_card(&mut self, index: usize) -> Option<Request> {
        self.go_to(At::Grid, index);
        self.asked.clear();
        let id = self.screen.cards()[index].to_owned();
        self.drawn(Event::Open(index, id));
        self.asked.pop()
    }

    pub fn pick(&mut self, input: PickerInput) {
        self.drawn(Event::Picker(input));
    }

    pub fn pick_all(&mut self, moves: &[Action]) {
        for action in moves {
            self.pick(PickerInput::Move(*action));
        }
    }

    /// The open picker.
    pub fn picker(&self) -> &Picker {
        self.screen.picker.as_ref().expect("the picker is open")
    }

    /// The picker's days with a release mark.
    pub fn picker_marks(&self) -> Vec<&str> {
        let cells = self.picker().cells.iter().filter(|cell| cell.release);
        cells.map(|cell| cell.label.as_str()).collect()
    }
}
