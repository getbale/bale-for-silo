//! The page's collections row, as `title.collections` gives it (`ItemCollectionsRow` in C#).

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use crate::catalog::card::Card;
use crate::catalog::landing::Landing;

/// The titles of the only collection that holds the page's title, or a card for each collection.
#[derive(Debug)]
pub struct Collections {
    pub facts: CollectionsFacts,
    pub cards: Landing,
}

#[derive(Debug, Deserialize)]
pub struct CollectionsFacts {
    pub title: String,
    /// The card of the only collection, which Explore all opens; None when the cards are collections.
    pub collection: Option<Value>,
    /// The type of the library each collection opens in, by the library's id.
    library_types: HashMap<String, String>,
}

impl Collections {
    /// The type of the library this collection's card opens in; None for any other card.
    pub fn library_type(&self, card: &Value) -> Option<&str> {
        let library = card["collection"]["library_id"].as_str()?;
        self.facts.library_types.get(library).map(String::as_str)
    }
}

/// The cards of a page that has one row, or none.
pub fn cards_of(page: &Landing) -> &[Arc<Card>] {
    page.rows.first().map_or(&[], |row| &row.cards)
}
