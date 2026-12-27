//! What the Requests page looks like.

use bale_core::api::ApiError;
use bale_core::request_calls::RequestRow;
use ui::landing_content::{Row, Shape, State};

use super::{Hero, RequestsPage, Shown, Step};
use crate::host::{Request, ToastKind};
use crate::landing_cards::{Draw, HeroUpdate, drawn_card};
use crate::request_texts;

impl RequestsPage {
    /// The rows, focus where it was, or that there are none.
    pub(super) fn show_rows(&mut self) {
        let (focus, at) = self.list.focus(&self.focus);
        self.focus = focus;
        if self.list.rows().is_empty() {
            self.shown = Shown::Empty;
            self.draw(Draw::State(State::Empty {
                heading: "Nothing here yet".to_owned(),
                hint: "Use Search to find a movie or series to request".to_owned(),
                button: None,
            }));
            return;
        }
        let rows = self.list.rows().iter().map(|row| self.drawn_row(row));
        let rows = rows.collect();
        self.shown = Shown::Rows;
        self.draw(Draw::Rows {
            rows,
            badges: None,
            focus: at,
        });
        self.draw(Draw::State(State::Content));
    }

    fn drawn_row(&self, row: &RequestRow) -> Row {
        let place = self.focus.cards.get(&row.key);
        let cards = row.cards.iter();
        let cards = cards.map(|card| drawn_card(card.face(), self.list.hero(card)));
        Row {
            column: place.map_or(0, |card| card.column),
            slot: place.map_or(0, |card| card.slot),
            title: row.title.clone(),
            shape: Shape::Poster,
            cards: cards.collect(),
            badges: None,
        }
    }

    /// Rows that are there stay.
    pub(super) fn show_failure(&mut self, error: &ApiError) {
        let message = request_texts::failure(error, request_texts::NO_LIST);
        if self.list.rows().is_empty() {
            self.shown = Shown::Failure;
            self.draw(Draw::State(State::Error {
                message,
                button: "Retry".to_owned(),
            }));
        } else {
            self.ask(Request::Toast {
                text: message,
                kind: ToastKind::Info,
            });
        }
    }

    /// Adds what a card's title says to its hero.
    pub(super) fn show_hero(&mut self, hero: Hero) {
        let Some(title) = hero.title else {
            return;
        };
        self.list.load(&hero.key, title);
        let card = self.list.card_of(&hero.key);
        let update = card.map(|card| HeroUpdate::new(&card.key, self.list.hero(card)));
        self.steps
            .extend(update.map(|update| Step::Draw(Draw::Hero(update))));
    }
}
