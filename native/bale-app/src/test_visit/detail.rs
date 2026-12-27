//! The drawn page of one title, with the focus model it has on the screen.

use ui::card_press::CardPress;
use ui::detail::{Detail, Move, without_content};
use ui::detail_content::{Event, Page as Content, State};
use ui::detail_event::Subject;
use ui::detail_loading::LoadingShape;
use ui::detail_page::{ActionKind, focusable_kinds, lead};
use ui::detail_place::{Drawing, FocusPlace, place_drawing, place_focus};
use ui::detail_rows::rail_height;
use ui::input::Action;
use ui::layout::{Layout, XBOX};

use super::{Library, Screen, Visit};
use crate::detail_cards::Draw;
use crate::page::Page;

pub struct DetailScreen {
    pub content: Content,
    pub state: State,
    model: Detail,
    layout: Layout,
    /// How often the title was drawn, its top alone, and how often the drawn page had to say again what has focus.
    pub drawings: usize,
    pub tops: usize,
    tells: usize,
    times_cards: bool,
    is_pressed: bool,
}

impl<P: Page<Drawn = Event, Draw = Draw>, L: Library> Visit<P, DetailScreen, L> {
    pub fn key(&mut self, action: Action) -> Move {
        if action.is_direction() {
            self.direction_pressed();
        }
        let before = self.screen.focus();
        let (moved, event) = self.screen.key(action);
        if self.screen.focus() != before {
            self.tell_focus();
        }
        if let Some(event) = event {
            self.drawn(event);
        }
        moved
    }

    /// The viewer goes in one direction until `name` has focus.
    pub fn go_to(&mut self, direction: Action, name: &str) {
        while self.on() != name {
            let moved = self.key(direction);
            assert_eq!(moved, Move::Moved, "{name} is not there");
        }
    }

    /// A short press. The page times one on a card, if it times any.
    pub fn select(&mut self) {
        let is_on_card = self.screen.subject().is_some_and(|on| on.is_card());
        if self.screen.times_cards && is_on_card {
            self.press_card(CardPress::Down);
            self.press_card(CardPress::Up);
        } else {
            self.key(Action::Select);
        }
    }

    /// The name of what has focus; empty for nothing.
    pub fn on(&self) -> String {
        let subject = self.screen.subject();
        subject.map(|subject| subject.name).unwrap_or_default()
    }

    /// The buttons' labels.
    pub fn buttons(&self) -> Vec<&str> {
        let actions = self.screen.content.actions.iter();
        actions.map(|action| action.label.as_str()).collect()
    }
}

impl DetailScreen {
    fn subject(&self) -> Option<Subject> {
        let content = &self.content;
        match &self.state {
            State::Error { button, .. } => Some(Subject::button(button)),
            State::Loading(_) => None,
            State::Content => Subject::focused(
                &self.model,
                &content.hero.synopsis,
                &content.actions,
                &content.sections,
            ),
        }
    }

    /// What a key does, and what the page is told of it (`DetailView::input`).
    fn key(&mut self, action: Action) -> (Move, Option<Event>) {
        if self.state != State::Content {
            let is_retry = matches!(self.state, State::Error { .. }) && action == Action::Select;
            return (without_content(action), is_retry.then_some(Event::Button));
        }
        let moved = self.model.press(action, false);
        let event = match moved {
            Move::Synopsis => Some(Event::Synopsis),
            Move::Action(index) => {
                let index = index + lead(&self.content.actions);
                let kind = self.content.actions[index].kind;
                let is_idle = matches!(kind, ActionKind::Requesting | ActionKind::ComingSoon);
                let kind = kind.name();
                (!is_idle).then_some(Event::Action { index, kind })
            }
            Move::Card(..) => self.subject().filter(Subject::is_card).map(Event::Card),
            Move::Tab => self.subject().map(Event::Tab),
            Move::Edge(direction) => Some(Event::Edge(direction)),
            Move::Nothing | Move::Moved | Move::Back | Move::LeaveUp => None,
        };
        (moved, event)
    }
}

impl Screen for DetailScreen {
    type Draw = Draw;
    type Told = Event;
    /// The place, with how often the drawn page had to say it again.
    type Focus = (Option<(i32, i32)>, usize);

    /// Its skeleton.
    fn new() -> Self {
        let layout = Layout::new(XBOX);
        let room = layout.safe_bottom - layout.first_row_line;
        let lift = layout.first_row_line - layout.logo.top;
        Self {
            content: Content::default(),
            state: State::Loading(LoadingShape::default()),
            model: Detail::new(room, lift),
            layout,
            drawings: 0,
            tops: 0,
            tells: 0,
            times_cards: false,
            is_pressed: false,
        }
    }

    fn focus(&self) -> Self::Focus {
        let place = self.subject().map(|on| (on.first, on.second));
        (place, self.tells)
    }

    fn focus_told(&self) -> Option<Event> {
        self.subject().map(Event::Focus)
    }

    fn times_cards(&self) -> bool {
        self.times_cards
    }

    fn pressed(&mut self) -> Option<Event> {
        let is_pressed = std::mem::take(&mut self.is_pressed);
        is_pressed.then(|| self.key(Action::Select).1)?
    }

    fn draw(&mut self, draw: Draw) {
        match draw {
            Draw::Page { page, focus } => {
                self.model.set_synopsis(!page.hero.synopsis.is_empty());
                self.model.set_actions(&focusable_kinds(&page.actions));
                let new = Drawing {
                    actions: &page.actions,
                    sections: &page.sections,
                    focus,
                };
                let layout = &self.layout;
                let old = &self.content.sections;
                place_drawing(&mut self.model, layout, old, new, |section| {
                    rail_height(layout, section)
                });
                self.model.settle();
                self.content = *page;
                self.state = State::Content;
                self.drawings += 1;
                self.tells += 1;
            }
            Draw::Top {
                hero,
                actions,
                focus,
            } => {
                assert_eq!(self.state, State::Content, "only a drawn page has a top");
                self.model.set_synopsis(!hero.synopsis.is_empty());
                self.model.set_actions(&focusable_kinds(&actions));
                if let Some(action) = focus {
                    place_focus(&mut self.model, &actions, FocusPlace::Action(action));
                }
                self.model.settle();
                (self.content.hero, self.content.actions) = (*hero, actions);
                self.tops += 1;
                self.tells += 1;
            }
            Draw::State(state) if state != self.state => {
                self.state = state;
                self.content = Content::default();
                self.model.set_sections(&[]);
                self.model.set_actions(&[]);
                self.model.set_synopsis(false);
                self.tells += 1;
            }
            Draw::State(_) => {}
            Draw::TimeCards => self.times_cards = true,
            Draw::PressCard => self.is_pressed = true,
        }
    }
}
