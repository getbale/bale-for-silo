//! The list of the Requests page (docs/ui/ui-pages.md B.2 item 12): the viewer's own requests, then the discover shelves.

use std::collections::HashMap;
use std::time::Instant;

use super::card::{LoadedTitle, RequestCard, addresses};
use super::memory::Viewer;
use crate::catalog::address::Address;
use crate::catalog::hero::Hero;

/// Its rows stay as they were read. What a request can have done to it is the memory's to say at the moment it is asked.
/// The default has no rows.
#[derive(Debug, Default)]
pub struct RequestList {
    viewer: Viewer,
    rows: Vec<RequestRow>,
    /// The titles read for a card's hero, by the card's key.
    loaded: HashMap<String, LoadedTitle>,
}

/// It has a card at least.
#[derive(Debug)]
pub struct RequestRow {
    pub key: String,
    pub title: String,
    pub cards: Vec<RequestCard>,
}

/// Where focus was: the row, and each row's card. It outlives the list it was made for: [`RequestList::focus`] finds the
/// same place in the next one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListFocus {
    /// None until the viewer moves.
    pub row: Option<String>,
    /// By the row's key. A row that is gone keeps only its slot.
    pub cards: HashMap<String, CardFocus>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardFocus {
    /// None for the row's first card.
    pub key: Option<String>,
    /// Its place in the row, which the next card takes over when it is gone.
    pub column: usize,
    /// The visible place the card had in the row.
    pub slot: usize,
}

/// What the viewer can do now about a request of their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub action: OfferedAction,
    /// The request's.
    pub id: String,
    /// How the request stands, in words.
    pub status: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferedAction {
    /// The request waits, and can be taken back.
    Cancel,
    /// It failed and delivered nothing: the list needn't keep it.
    Remove,
}

impl RequestList {
    pub(super) fn new(viewer: Viewer, rows: Vec<RequestRow>) -> Self {
        Self {
            viewer,
            rows,
            loaded: HashMap::new(),
        }
    }

    pub fn rows(&self) -> &[RequestRow] {
        &self.rows
    }

    pub fn card(&self, row: usize, column: usize) -> Option<&RequestCard> {
        self.rows.get(row)?.cards.get(column)
    }

    /// The first card with this key.
    pub fn card_of(&self, key: &str) -> Option<&RequestCard> {
        self.cards().find(|card| card.key == key)
    }

    /// The hero of a card, with what its title says once that was read.
    pub fn hero<'a>(&'a self, card: &'a RequestCard) -> Hero<'a> {
        card.hero(self.loaded.get(&card.key))
    }

    /// Keeps what a card's title says for its hero.
    pub fn load(&mut self, key: &str, title: LoadedTitle) {
        self.loaded.insert(key.to_owned(), title);
    }

    /// Every card has the hero it was read with again.
    pub fn forget_titles(&mut self) {
        self.loaded.clear();
    }

    fn cards(&self) -> impl Iterator<Item = &RequestCard> {
        self.rows.iter().flat_map(|row| &row.cards)
    }

    /// Where focus is in these rows when it was at `before`, and the row and column of that. A card that is gone, taken
    /// back or removed, hands it to the one in its place, a row that is gone to the first row (TvRequestsPage.kt).
    pub fn focus(&self, before: &ListFocus) -> (ListFocus, (usize, usize)) {
        let cards = before.cards.iter().map(|(row_key, saved)| {
            let row = self.rows.iter().find(|row| row.key == *row_key);
            let column = row.zip(saved.key.as_deref());
            let column = column.map(|(row, key)| row.column_of(key, saved.column));
            let card = row.zip(column).and_then(|(row, at)| row.cards.get(at));
            let now = CardFocus {
                key: card.map(|card| card.key.clone()),
                column: column.unwrap_or_default(),
                slot: saved.slot,
            };
            (row_key.clone(), now)
        });
        let cards: HashMap<String, CardFocus> = cards.collect();
        let is_it = |key: &String| self.rows.iter().position(|row| row.key == *key);
        let row = before.row.as_ref().and_then(is_it).unwrap_or_default();
        let key = self.rows.get(row).map(|row| &row.key);
        let column = key.and_then(|key| Some(cards.get(key)?.column));
        let focus = ListFocus {
            row: before.row.as_ref().and(key.cloned()),
            cards,
        };
        (focus, (row, column.unwrap_or_default()))
    }

    /// Cancel for a request that waits, Remove for a failed one that delivered nothing (TvRequestItem.actions); None for a
    /// card that is no request of the viewer's own, and while that is on its way or not confirmed.
    pub fn offer(&self, card: &RequestCard) -> Option<Offer> {
        self.offer_for(card.own.as_ref()?.id())
    }

    /// [`Self::offer`] for one of the viewer's own requests.
    pub fn offer_for(&self, id: &str) -> Option<Offer> {
        let state = self.viewer.state().ok()?;
        let own = state.request(id)?;
        let action = if state.allows_cancel(own, Instant::now()) {
            OfferedAction::Cancel
        } else if state.allows_remove(own) {
            OfferedAction::Remove
        } else {
            return None;
        };
        Some(Offer {
            action,
            id: id.to_owned(),
            status: own.progress.label.clone(),
        })
    }

    /// Whether the request is one of the cards.
    pub fn lists(&self, id: &str) -> bool {
        self.cards()
            .any(|card| card.own.as_ref().is_some_and(|own| own.id() == id))
    }

    /// The address behind each picture key of the list; None for one it doesn't have.
    pub fn pictures(&self, keys: Vec<String>) -> Vec<(String, Option<Address>)> {
        let cards = self
            .cards()
            .flat_map(|card| [card.poster.as_ref(), card.backdrop.as_ref()]);
        let logos = self.loaded.values().map(|title| title.logo.as_ref());
        addresses(keys, cards.chain(logos).flatten())
    }
}

impl ListFocus {
    /// The viewer moved to a card.
    pub fn moved_to(&mut self, row: &str, card: CardFocus) {
        self.row = Some(row.to_owned());
        self.cards.insert(row.to_owned(), card);
    }

    /// Back to every row's first card. Where a row's card stands in view stays.
    pub fn restart(&mut self) {
        self.row = None;
        for card in self.cards.values_mut() {
            *card = CardFocus {
                slot: card.slot,
                ..CardFocus::default()
            };
        }
    }
}

impl RequestRow {
    /// Where the card `key` is; one that is gone has given its place `old` to another.
    fn column_of(&self, key: &str, old: usize) -> usize {
        let is_it = |card: &RequestCard| card.key == key;
        match self.cards.get(old) {
            // A shelf may have a title twice.
            Some(card) if is_it(card) => old,
            _ => {
                let last = self.cards.len().saturating_sub(1);
                let column = self.cards.iter().position(is_it);
                column.unwrap_or(old.min(last))
            }
        }
    }
}

#[cfg(test)]
mod tests;
