//! A page's rows and the questions about them: a landing (Home, a library's Recommended, For You) or a grid.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::card::Card;
use super::edits;
use super::grid_json::{GridOptions, grid_json};
use super::landing_json::{LandingOptions, landing_json};
use super::rows::Row;
use crate::rail::focus::{self, ReturnTarget, resolve_return};

/// Explore all's identity in its row (`BrowseFocus.ExploreAllKey`).
pub const EXPLORE_ALL_KEY: &str = "\0explore-all";

/// A card by its place; Explore all is the column after the last card.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Position {
    row: i32,
    column: i32,
}

impl Position {
    fn row_in(self, rows: &[Row]) -> Option<&Row> {
        rows.get(usize::try_from(self.row).ok()?)
    }

    pub fn card_in(self, rows: &[Row]) -> Option<&Card> {
        let cards = &self.row_in(rows)?.cards;
        cards
            .get(usize::try_from(self.column).ok()?)
            .map(|card| &**card)
    }
}

/// A card's identity, to find it again in other rows (`BrowseReturnTarget`).
#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Target {
    section_id: String,
    item_id: String,
    section_index: i32,
    item_index: i32,
}

#[derive(Deserialize)]
struct PictureKeys {
    keys: Vec<String>,
}

/// How the rows are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    /// A landing's rows, each a rail, under the focused card's hero.
    Rows,
    /// The cards of the only row, line after line.
    Grid,
    /// A grid's rows, each a shelf of collections under its name.
    Shelves,
}

#[derive(Debug)]
pub struct Landing {
    pub rows: Vec<Row>,
    pub layout: Layout,
}

impl Landing {
    fn cards(&self) -> impl Iterator<Item = &Card> {
        self.rows
            .iter()
            .flat_map(|row| row.cards.iter().map(|card| &**card))
    }

    /// Answers `name`; `None` when there is no such question.
    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        use super::answer;
        Some(match name {
            "rows" => answer(name, input, |(): ()| {
                self.rows.iter().map(Row::facts).collect::<Vec<Value>>()
            }),
            "card" => answer(name, input, |at: Position| {
                at.card_in(&self.rows).map(Card::facts)
            }),
            "landing" => answer(name, input, |options: LandingOptions| {
                landing_json(&self.rows, &options)
            }),
            "grid" => answer(name, input, |options: GridOptions| {
                grid_json(&self.rows, self.layout == Layout::Shelves, &options)
            }),
            "languages" => answer(name, input, |(): ()| self.languages()),
            "pictures" => answer(name, input, |asked: PictureKeys| self.pictures(&asked.keys)),
            "focus" => answer(name, input, |target: Option<Target>| self.focus(target?)),
            "target" => answer(name, input, |at: Position| self.target(at)),
            _ => return None,
        })
    }

    /// The page after the edit `name`; `None` when there is no such edit. `other` is a page the edit takes cards from.
    pub fn edit(
        &self,
        other: Option<&Self>,
        name: &str,
        input: &[u8],
    ) -> Option<Result<Self, String>> {
        use super::argument;
        let rows = &self.rows;
        let edited = match name {
            "flags" => argument(name, input).map(|edit| edits::flags(rows, &edit)),
            "restore" => match other {
                Some(other) => {
                    argument(name, input).map(|edit| edits::restore(rows, &other.rows, &edit))
                }
                None => Err(format!("{name} needs a page to take cards from")),
            },
            "append" => match other {
                Some(other) if self.layout == Layout::Grid && other.layout == Layout::Grid => {
                    Ok(edits::append(rows, &other.rows))
                }
                _ => Err(format!("{name} needs two pages of a grid")),
            },
            "dismiss" => argument(name, input).map(|at| edits::dismiss(rows, at)),
            _ => return None,
        };
        Some(edited.map(|rows| Self {
            rows,
            layout: self.layout,
        }))
    }

    /// The original languages of the cards, each code once.
    fn languages(&self) -> Vec<&str> {
        let mut seen = HashSet::new();
        self.cards()
            .filter_map(Card::original_language)
            .filter(|code| seen.insert(*code))
            .collect()
    }

    /// The address each picture key stands for. One picture may have several, signed at different times: the last one
    /// drawn counts, as in `RustUi.PictureKey`.
    fn pictures(&self, keys: &[String]) -> Vec<Option<&str>> {
        let addresses: HashMap<&str, &str> = self
            .cards()
            .flat_map(|card| {
                // A grid draws nothing else of a card.
                if self.layout != Layout::Rows {
                    return [card.image.as_ref(), None, None, None, None];
                }
                let (art, poster) = match &card.art {
                    Some(art) => (Some(&art.address), art.poster.as_ref()),
                    None => (None, None),
                };
                let (logo, backdrop) = (card.logo.as_ref(), card.backdrop.as_ref());
                [card.image.as_ref(), art, poster, logo, backdrop]
            })
            .flatten()
            .map(|address| (address.key(), address.url()))
            .collect();
        keys.iter()
            .map(|key| addresses.get(key.as_str()).copied())
            .collect()
    }

    /// Where focus goes: the remembered card by its row and identity, else the nearest (`RustLandingItems.Focus`).
    fn focus(&self, target: Target) -> Option<Position> {
        let utf16 = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let rows: Vec<focus::Row> = self
            .rows
            .iter()
            .map(|row| focus::Row {
                id: utf16(&row.id),
                cards: row
                    .cards
                    .iter()
                    .map(|card| focus::Card {
                        content_id: utf16(&card.content_id),
                        key: utf16(&row.card_key(card)),
                    })
                    .collect(),
                explore_all: row.offers_explore_all(),
            })
            .collect();
        let target = ReturnTarget {
            section_id: utf16(&target.section_id),
            item_id: utf16(&target.item_id),
            section_index: target.section_index,
            item_index: target.item_index,
        };
        resolve_return(&rows, Some(&target)).map(|found| Position {
            row: found.section_index,
            column: found.item_index,
        })
    }

    /// What identifies the card at this place (`RustLandingItems.Target`).
    fn target(&self, at: Position) -> Option<Target> {
        let row = at.row_in(&self.rows)?;
        let column = usize::try_from(at.column).ok()?;
        let item_id = match row.cards.get(column) {
            Some(card) => row.card_key(card).into_owned(),
            None if column == row.cards.len() && row.offers_explore_all() => {
                EXPLORE_ALL_KEY.to_owned()
            }
            None => return None,
        };
        Some(Target {
            section_id: row.id.clone(),
            item_id,
            section_index: at.row,
            item_index: at.column,
        })
    }
}
