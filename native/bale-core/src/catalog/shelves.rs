//! A library's Collections list: one row per shelf, every collection a poster card (`LibraryCollectionsSource`).

use std::sync::Arc;

use super::Page;
use super::address::Resolver;
use super::card::Card;
use super::collections::{CollectionTarget, SECTION_TYPE};
use super::landing::{Landing, Layout};
use super::rows::Row;
use super::wire::LibraryCollectionCard;

pub struct Shelf {
    /// Empty for the shelf without a name.
    pub name: String,
    pub user_collections: bool,
    pub collections: Vec<LibraryCollectionCard>,
}

impl Shelf {
    pub fn unnamed(collections: Option<Vec<LibraryCollectionCard>>) -> Self {
        Self {
            name: String::new(),
            user_collections: false,
            collections: collections.unwrap_or_default(),
        }
    }
}

/// A collection may be on several shelves, and stays on each. A row's id is its number, as two shelves may share a name.
pub fn page(shelves: Vec<Shelf>, library_id: &str, server: &str) -> Page {
    let resolver = Resolver::new(server);
    let rows = shelves.into_iter().enumerate().map(|(number, shelf)| {
        let cards = shelf.collections.into_iter().map(|collection| {
            let id = collection.id.unwrap_or_default();
            Arc::new(Card {
                content_id: id.clone(),
                kind: "collection".to_owned(),
                title: collection.title.unwrap_or_default(),
                image: resolver.resolve(collection.poster_url.as_deref()),
                collection: Some(CollectionTarget {
                    id,
                    user_collection: shelf.user_collections,
                    library_id: (!shelf.user_collections).then(|| library_id.to_owned()),
                    creator_profile_id: None,
                }),
                ..Card::default()
            })
        });
        Row {
            id: number.to_string(),
            title: shelf.name,
            section_type: SECTION_TYPE.to_owned(),
            cards: cards.collect(),
            ..Row::default()
        }
    });
    Page::Landing(Landing {
        rows: rows.collect(),
        layout: Layout::Shelves,
    })
}
