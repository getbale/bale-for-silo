//! A landing page (Home, a library's Recommended, For You): its rows and the questions about them.

use serde::Deserialize;
use serde_json::Value;

use super::card::Card;
use super::rows::Row;

/// A card by its place; Explore all is the column after the last card.
#[derive(Clone, Copy, Deserialize)]
struct Position {
    row: i32,
    column: i32,
}

#[derive(Debug)]
pub struct Landing {
    pub rows: Vec<Row>,
}

impl Landing {
    fn row(&self, row: i32) -> Option<&Row> {
        self.rows.get(usize::try_from(row).ok()?)
    }

    fn card(&self, at: Position) -> Option<&Card> {
        let cards = &self.row(at.row)?.cards;
        cards
            .get(usize::try_from(at.column).ok()?)
            .map(|card| &**card)
    }

    /// Answers `name`; `None` when there is no such question.
    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        use super::answer;
        Some(match name {
            "rows" => answer(name, input, |(): ()| {
                self.rows.iter().map(Row::facts).collect::<Vec<Value>>()
            }),
            "card" => answer(name, input, |at: Position| self.card(at).map(Card::facts)),
            _ => return None,
        })
    }
}
