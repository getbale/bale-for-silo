//! The Requests page (docs/ui/ui-pages.md B.2 item 12): the viewer's own requests, then the discover shelves.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::card::{LoadedTitle, RequestCard, addresses};
use super::detail_page::RequestDetailPage;
use super::memory::Viewer;
use super::own_requests::OwnRequest;
use super::rules::{rows_arguments, text_of};
use crate::catalog::address::Address;
use crate::catalog::landing_json::{LandingJson, LandingRow};
use crate::catalog::wire::requests::Discovery;
use crate::catalog::{answer, argument};
use crate::request_presentation::can_request;
use crate::request_rows;

/// It never changes: an edit makes a new one that shares the rows. What a request can have done to it is the memory's to
/// say at the moment it is asked.
#[derive(Debug)]
pub struct RequestsPage {
    viewer: Viewer,
    rows: Arc<Vec<RequestRow>>,
    /// The titles read for a card's hero, by the card's key.
    loaded: HashMap<String, Arc<LoadedTitle>>,
}

/// It has a card at least.
#[derive(Debug)]
pub struct RequestRow {
    pub key: String,
    pub title: String,
    pub cards: Vec<RequestCard>,
}

/// Where focus was: the row, and each row's card. C# keeps it from one page to the next.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
struct ListFocus {
    /// None until the viewer moves.
    row: Option<String>,
    /// By the row's key. A row that is gone keeps only its slot.
    cards: HashMap<String, CardFocus>,
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
struct CardFocus {
    key: Option<String>,
    column: usize,
    /// The visible place the card had in the row.
    slot: i32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Position {
    row: usize,
    column: usize,
}

#[derive(Serialize)]
struct FocusNow {
    #[serde(flatten)]
    focus: ListFocus,
    /// Where that is.
    at: Position,
}

#[derive(Serialize)]
struct RowFacts<'a> {
    key: &'a str,
    cards: usize,
}

/// What opening a card and holding Select on it need.
#[derive(Serialize)]
struct CardFacts<'a> {
    key: &'a str,
    title: &'a str,
    #[serde(rename = "type")]
    media_type: &'a str,
    tmdb_id: i64,
    /// Select opens this title of the library.
    library: Option<&'a str>,
    /// Else Select opens the title's request page, which TV has for this type.
    has_request_page: bool,
    offer: Option<Offer<'a>>,
}

/// What the viewer can do now about a request of their own.
#[derive(Serialize)]
struct Offer<'a> {
    action: &'static str,
    id: &'a str,
    /// How the request stands, in words.
    status: String,
}

#[derive(Deserialize)]
struct PictureKeys {
    keys: Vec<String>,
}

#[derive(Deserialize)]
struct TitleEdit {
    /// The card's.
    key: String,
    /// The address of the same title's logo in the library.
    logo: Option<String>,
}

impl RequestsPage {
    pub(super) fn new(viewer: Viewer, rows: Vec<RequestRow>) -> Self {
        Self {
            viewer,
            rows: Arc::new(rows),
            loaded: HashMap::new(),
        }
    }

    /// `discovery`: every section has its results.
    pub(super) fn of(viewer: Viewer, own: &[Arc<OwnRequest>], discovery: &Discovery) -> Self {
        let sections = discovery.items.as_ref().map_or(&[][..], |items| &items.0);
        let result = |section: usize, index: usize| {
            let results = sections[section].results.as_ref()?;
            Some(RequestCard::of_result(&results.0[index]))
        };
        let rows = request_rows::rows(&rows_arguments(own, discovery));
        let rows = rows.into_iter().map(|row| {
            let cards = row.items.iter().filter_map(|item| match item.section {
                Some(section) => result(section, item.index),
                None => Some(RequestCard::of_own(&own[item.index])),
            });
            RequestRow {
                key: row.key,
                title: row.title,
                cards: cards.collect(),
            }
        });
        Self::new(viewer, rows.collect())
    }

    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        Some(match name {
            "rows" => answer(name, input, |(): ()| self.row_facts()),
            "focus" => answer(name, input, |before: ListFocus| self.focus(before)),
            "draw" => answer(name, input, |focus: ListFocus| self.drawing(&focus)),
            "card" => answer(name, input, |at: Position| self.card_facts(at)),
            "lists" => answer(name, input, |id: String| self.lists(&id)),
            "hero" => answer(name, input, |key: String| {
                let loaded = self.loaded.get(&key)?;
                Some(self.card(&key)?.hero_update(loaded))
            }),
            "pictures" => answer(name, input, |asked: PictureKeys| self.pictures(&asked.keys)),
            _ => return None,
        })
    }

    /// Applies the edit `name`; None when the page has no such edit.
    pub fn edit(
        &self,
        title: &RequestDetailPage,
        name: &str,
        input: &[u8],
    ) -> Option<Result<Self, String>> {
        (name == "title").then(|| argument(name, input).map(|edit| self.with_title(title, edit)))
    }

    /// The page with the hero that `title`, once read, has for its card.
    fn with_title(&self, title: &RequestDetailPage, edit: TitleEdit) -> Self {
        let logo = edit.logo.as_deref().and_then(Address::web);
        let mut loaded = self.loaded.clone();
        loaded.insert(edit.key, Arc::new(title.loaded_title(logo)));
        Self {
            viewer: self.viewer.clone(),
            rows: Arc::clone(&self.rows),
            loaded,
        }
    }

    fn cards(&self) -> impl Iterator<Item = &RequestCard> {
        self.rows.iter().flat_map(|row| &row.cards)
    }

    fn card(&self, key: &str) -> Option<&RequestCard> {
        self.cards().find(|card| card.key == key)
    }

    fn row_facts(&self) -> Vec<RowFacts<'_>> {
        let rows = self.rows.iter().map(|row| RowFacts {
            key: &row.key,
            cards: row.cards.len(),
        });
        rows.collect()
    }

    /// Where focus is in these rows when it was at `before`. A card that is gone, taken back or removed, hands it to the
    /// one in its place, a row that is gone to the first row (TvRequestsPage.kt).
    fn focus(&self, before: ListFocus) -> FocusNow {
        let cards = before.cards.into_iter().map(|(row_key, saved)| {
            let row = self.rows.iter().find(|row| row.key == row_key);
            let column = row.zip(saved.key.as_deref());
            let column = column.map(|(row, key)| row.column_of(key, saved.column));
            let card = row.zip(column).and_then(|(row, at)| row.cards.get(at));
            let now = CardFocus {
                key: card.map(|card| card.key.clone()),
                column: column.unwrap_or_default(),
                slot: saved.slot,
            };
            (row_key, now)
        });
        let cards: HashMap<String, CardFocus> = cards.collect();
        let is_it = |key: &String| self.rows.iter().position(|row| row.key == *key);
        let row = before.row.as_ref().and_then(is_it).unwrap_or_default();
        let key = self.rows.get(row).map(|row| &row.key);
        let column = key.and_then(|key| Some(cards.get(key)?.column));
        FocusNow {
            at: Position {
                row,
                column: column.unwrap_or_default(),
            },
            focus: ListFocus {
                row: before.row.and(key.cloned()),
                cards,
            },
        }
    }

    /// What `bale_ui_landing_set_rows` reads.
    fn drawing(&self, focus: &ListFocus) -> LandingJson<'_> {
        LandingJson::posters(self.rows.iter().map(|row| {
            let place = focus.cards.get(&row.key).map(|saved| {
                let column = saved.key.as_deref();
                let column = column.map(|key| row.column_of(key, saved.column));
                (column.unwrap_or_default(), saved.slot)
            });
            let cards = row.cards.iter().map(|card| {
                let loaded = self.loaded.get(&card.key);
                (card.face(), card.hero(loaded.map(|title| &**title)))
            });
            LandingRow::posters(&row.title, place.unwrap_or_default(), cards)
        }))
    }

    fn card_facts(&self, at: Position) -> Option<CardFacts<'_>> {
        let card = self.rows.get(at.row)?.cards.get(at.column)?;
        Some(CardFacts {
            key: &card.key,
            title: &card.title,
            media_type: &card.id.media_type,
            tmdb_id: card.id.tmdb_id,
            library: card.library(),
            has_request_page: can_request(Some(&card.id.media_type)),
            offer: card.own.as_ref().and_then(|own| self.offer(own.id())),
        })
    }

    /// Cancel for a request that waits, Remove for a failed one that delivered nothing (TvRequestItem.actions); None
    /// also while that is on its way or not confirmed.
    fn offer<'a>(&self, id: &'a str) -> Option<Offer<'a>> {
        let state = self.viewer.state().ok()?;
        let own = state.request(id)?;
        let action = if state.allows_cancel(own, Instant::now()) {
            "cancel"
        } else if state.allows_remove(own) {
            "remove"
        } else {
            return None;
        };
        Some(Offer {
            action,
            id,
            status: text_of(&own.progress.long_label),
        })
    }

    /// Whether the request is one of the cards.
    fn lists(&self, id: &str) -> bool {
        self.cards()
            .any(|card| card.own.as_ref().is_some_and(|own| own.id() == id))
    }

    fn pictures(&self, keys: &[String]) -> Vec<Option<&str>> {
        let cards = self
            .cards()
            .flat_map(|card| [card.poster.as_ref(), card.backdrop.as_ref()]);
        let logos = self.loaded.values().map(|title| title.logo.as_ref());
        addresses(keys, cards.chain(logos).flatten())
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
