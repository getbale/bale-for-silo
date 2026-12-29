//! The rows' answers by name (`catalog::by_name`).

use serde::Deserialize;
use serde_json::Value;

use super::{Landing, Layout, Position};
use crate::catalog::answer;
use crate::catalog::card::Card;
use crate::catalog::grid_json::{GridOptions, grid_json};
use crate::catalog::rows::Row;

#[derive(Deserialize)]
struct PictureKeys {
    keys: Vec<String>,
}

impl Landing {
    /// Answers `name`; `None` when there is no such question.
    pub fn answer(&self, name: &str, input: &[u8]) -> Option<Result<Vec<u8>, String>> {
        Some(match name {
            "rows" => answer(name, input, |(): ()| {
                self.rows.iter().map(Row::facts).collect::<Vec<Value>>()
            }),
            "card" => answer(name, input, |at: Position| {
                at.card_in(&self.rows).map(Card::facts)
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
            "pictures" => answer(name, input, |asked: PictureKeys| self.pictures(&asked.keys)),
            "target" => answer(name, input, |at: Position| self.target(at)),
            _ => return None,
        })
    }
}
