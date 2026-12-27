//! A page's rows and the questions about them: a landing (Home, a library's Recommended, For You) or a grid.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::address::Address;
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
    pub row: i32,
    pub column: i32,
}

impl Position {
    pub fn new(row: usize, column: usize) -> Self {
        let number = |place| i32::try_from(place).unwrap_or(i32::MAX);
        Self {
            row: number(row),
            column: number(column),
        }
    }

    pub fn row_in(self, rows: &[Row]) -> Option<&Row> {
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
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Target {
    pub section_id: String,
    pub item_id: String,
    pub section_index: i32,
    pub item_index: i32,
}

#[derive(Deserialize)]
struct PictureKeys {
    keys: Vec<String>,
}

/// What the Home rows editor shows of a row (TvHomeSectionsEditor.kt).
#[derive(Serialize)]
struct Preview<'a> {
    id: &'a str,
    title: &'a str,
    /// The section's own count, else that of its cards.
    count: i64,
    pictures: Vec<&'a str>,
}

impl<'a> Preview<'a> {
    fn of(row: &'a Row) -> Self {
        let pictures = row.cards.iter().filter_map(|card| {
            let picture = card.backdrop.as_ref().or(card.image.as_ref())?;
            Some(picture.url())
        });
        Self {
            id: &row.id,
            title: &row.title,
            count: match row.total_count {
                1.. => row.total_count,
                _ => row.cards.len() as i64,
            },
            pictures: pictures.take(3).collect(),
        }
    }
}

/// An AV1 title as the badges of its best file name it ("4K", "HDR10"; no HDR badge for SDR).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Av1Title {
    pub resolution: Option<String>,
    pub hdr: Option<String>,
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

/// A clone shares the cards.
#[derive(Clone, Debug)]
pub struct Landing {
    pub rows: Vec<Row>,
    pub layout: Layout,
}

impl Landing {
    /// A landing with these rows.
    pub fn of_rows(rows: Vec<Row>) -> Self {
        Self {
            rows,
            layout: Layout::Rows,
        }
    }

    /// The page with other rows, drawn as its own were.
    pub fn with_rows(&self, rows: Vec<Row>) -> Self {
        Self {
            rows,
            layout: self.layout,
        }
    }

    /// A grid's page with the cards of its `next` page that it doesn't have yet. Only a grid has one.
    pub fn append(&self, next: &Self) -> Result<Self, String> {
        if self.layout != Layout::Grid || next.layout != Layout::Grid {
            return Err("only a grid has a next page".to_owned());
        }
        Ok(self.with_rows(edits::append(&self.rows, &next.rows)))
    }

    /// The cards, row after row.
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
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
            "index" => answer(name, input, |content_id: String| {
                self.cards().position(|card| card.content_id == content_id)
            }),
            "names" => answer(name, input, |from: usize| {
                let names = self.cards().skip(from).map(|card| card.title.as_str());
                names.collect::<Vec<_>>()
            }),
            "av1_title" => answer(name, input, |(): ()| self.av1_title()),
            "around" => answer(name, input, |at: Position| self.around(at)),
            "previews" => answer(name, input, |(): ()| {
                self.rows.iter().map(Preview::of).collect::<Vec<_>>()
            }),
            "pictures" => answer(name, input, |asked: PictureKeys| self.pictures(&asked.keys)),
            "focus" => answer(name, input, |target: Option<Target>| self.focus(&target?)),
            "target" => answer(name, input, |at: Position| self.target(at)),
            _ => return None,
        })
    }

    /// The page after the edit `name`; `None` when there is no such edit. `other` is a page the edit takes cards from, or the one
    /// the dismissed card was pressed in when it isn't this one.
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
            "dismiss" => argument(name, input).map(|at| {
                let pressed = other.map_or(rows, |other| &other.rows);
                edits::dismiss(rows, pressed, at)
            }),
            _ => return None,
        };
        Some(edited.map(|rows| Self {
            rows,
            layout: self.layout,
        }))
    }

    /// The first AV1 title, from the top row on.
    pub fn av1_title(&self) -> Option<Av1Title> {
        fn label<'a>(card: &'a Card, badge: &str) -> Option<&'a str> {
            Some(card.badge(badge)?.label.as_str())
        }
        let is_av1 = |card: &&Card| {
            label(card, "video_codec").is_some_and(|codec| codec.eq_ignore_ascii_case("av1"))
        };
        let card = self.cards().find(is_av1)?;
        Some(Av1Title {
            resolution: label(card, "resolution").map(str::to_owned),
            hdr: label(card, "hdr").map(str::to_owned),
        })
    }

    /// The titles whose details a hero may need next: those of the card at this place and of the two on each side of
    /// it, with an episode's series. A collection's id names no title (TvSkylineSectionFeed.kt fetchDetail).
    pub fn around(&self, at: Position) -> Vec<&str> {
        const EACH_SIDE: i32 = 2;
        let columns = at.column.saturating_sub(EACH_SIDE)..=at.column.saturating_add(EACH_SIDE);
        columns
            .filter_map(|column| Position { column, ..at }.card_in(&self.rows))
            .filter(|card| card.collection.is_none())
            .flat_map(|card| {
                let series = card.series_id.as_deref();
                [
                    Some(card.content_id.as_str()),
                    series.filter(|_| card.kind == "episode"),
                ]
            })
            .flatten()
            .collect()
    }

    /// The address each picture key stands for. One picture may have several, signed at different times: the last one
    /// drawn counts.
    pub fn pictures(&self, keys: &[String]) -> Vec<Option<&Address>> {
        let addresses: HashMap<&str, &Address> = self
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
            .map(|address| (address.key(), address))
            .collect();
        keys.iter()
            .map(|key| addresses.get(key.as_str()).copied())
            .collect()
    }

    /// Where focus goes: the remembered card by its row and identity, else the nearest (`rail/focus.rs`).
    pub fn focus(&self, target: &Target) -> Option<Position> {
        let utf16 = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let rows: Vec<focus::Row> = self
            .rows
            .iter()
            .map(|row| focus::Row {
                id: utf16(&row.id),
                cards: row
                    .cards
                    .iter()
                    .map(|card| utf16(&row.card_key(card)))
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

    /// What identifies the card at this place.
    pub fn target(&self, at: Position) -> Option<Target> {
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

#[cfg(test)]
pub mod tests;
