//! The page's rows of other titles: similar ones, and the collections that hold the page's title.

use std::collections::HashMap;
use std::sync::Arc;

use crate::catalog::card::Card;
use crate::catalog::collections::CollectionTarget;
use crate::catalog::edits;
use crate::catalog::landing::Landing;
use crate::title_calls::CollectionsRow;

/// A row as the server gave it, but for what the card menu has changed.
#[derive(Debug)]
pub struct OtherTitles {
    /// Has one row, or none without a card.
    page: Landing,
    /// Each changed card before its last change.
    before: HashMap<String, Arc<Card>>,
}

impl From<Landing> for OtherTitles {
    fn from(page: Landing) -> Self {
        Self {
            page,
            before: HashMap::new(),
        }
    }
}

impl OtherTitles {
    pub fn cards(&self) -> &[Arc<Card>] {
        self.page.rows.first().map_or(&[], |row| &row.cards)
    }

    /// Shows a change of the card menu. False when it isn't on a card of this row.
    pub fn change(&mut self, edit: &edits::Flags) -> bool {
        let mut cards = self.cards().iter();
        let card = cards.find(|card| card.content_id == edit.content_id);
        let Some(card) = card.cloned() else {
            return false;
        };
        self.before.insert(edit.content_id.clone(), card);
        self.page = self.page.with_rows(edits::flags(&self.page.rows, edit));
        true
    }

    /// The server refused the last change of this card.
    pub fn restore(&mut self, id: &str) -> bool {
        let Some(before) = self.before.remove(id) else {
            return false;
        };
        let cards = self.page.rows.iter_mut().flat_map(|row| &mut row.cards);
        for card in cards.filter(|card| card.content_id == id) {
            *card = Arc::clone(&before);
        }
        true
    }
}

/// The page's collections row: the titles of the only collection that holds the page's title, or a card for each
/// collection.
#[derive(Debug)]
pub struct Collections {
    pub facts: CollectionsRow,
    pub titles: OtherTitles,
}

impl Collections {
    /// The type of the library this collection opens in.
    pub fn library_type(&self, collection: &CollectionTarget) -> Option<&str> {
        let library = collection.library_id.as_ref()?;
        self.facts.library_types.get(library).map(String::as_str)
    }
}
