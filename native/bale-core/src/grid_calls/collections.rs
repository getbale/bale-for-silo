//! A library's Collections list (in C#: `LibraryLoaderReference.CollectionsAsync`;
//! TvLibraryDetailViewModel.buildCollectionSections).

use std::hash::{DefaultHasher, Hash};

use serde::Deserialize;

use super::{GridAnswer, GridFacts};
use crate::api::{Api, ApiError, encoded};
use crate::catalog::Page;
use crate::catalog::shelves::{self, Shelf};
use crate::catalog::wire::LibraryCollections;
use crate::page_calls::{digest_text, read_answer};

#[derive(Deserialize)]
pub struct CollectionsArguments {
    pub library_id: String,
    pub shown: Option<String>,
}

pub fn collections(api: Api, arguments: &CollectionsArguments) -> Result<GridAnswer, ApiError> {
    let library_id = arguments.library_id.as_str();
    let body = answer(api, library_id)?;
    let mut digest = DefaultHasher::new();
    ("library.collections", library_id, &body).hash(&mut digest);
    let digest = digest_text(&digest);
    let shelves = shelves(read_answer(&body)?);
    let total = shelves.iter().map(|shelf| shelf.collections.len() as i64);
    let total = total.sum();
    let unchanged = arguments.shown.as_ref() == Some(&digest);
    Ok(GridAnswer {
        page: (!unchanged).then(|| Page::Landing(shelves::page(shelves, library_id, api.server))),
        facts: GridFacts {
            next: None,
            total: Some(total),
            total_exact: true,
            total_said: Some(total),
            library_has_items: None,
            digest,
            unchanged,
        },
    })
}

/// A library's collections for a list that isn't of cards.
pub fn library_shelves(api: Api, library_id: &str) -> Result<Vec<Shelf>, ApiError> {
    read_answer(&answer(api, library_id)?).map(shelves)
}

fn answer(api: Api, library_id: &str) -> Result<Vec<u8>, ApiError> {
    let path = format!("/api/v2/library/{}/collections", encoded(library_id));
    api.get_bytes(&path, &[])
}

/// The shelves with a collection in the server's order, the ungrouped collections woven in as a shelf without a name.
fn shelves(answer: LibraryCollections) -> Vec<Shelf> {
    let groups = answer.groups.unwrap_or_default();
    let mut shelves = Vec::new();
    if groups.is_empty() && answer.ungrouped.is_none() {
        shelves.push((0, Shelf::unnamed(answer.collections)));
    }
    for group in groups {
        let shelf = Shelf {
            name: group.name.unwrap_or_default(),
            user_collections: group.kind.as_deref() == Some("user_collections"),
            collections: group.collections.unwrap_or_default(),
        };
        shelves.push((group.sort_order.unwrap_or(0), shelf));
    }
    if let Some(ungrouped) = answer.ungrouped {
        let shelf = Shelf::unnamed(ungrouped.collections);
        shelves.push((ungrouped.sort_order.unwrap_or(0), shelf));
    }
    shelves.retain(|(_, shelf)| !shelf.collections.is_empty());
    shelves.sort_by_key(|(order, _)| *order);
    shelves.into_iter().map(|(_, shelf)| shelf).collect()
}
