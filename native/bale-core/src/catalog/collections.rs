//! Rows of collections (section type `collection_posters`): their cards come in `collections`, not `items`
//! (`CollectionRows`; Android TV's SectionModels.kt, TvHomeSections.withTvShownCollections and TvCollectionRow.kt).
//!
//! The caption under a card ("by Name", "3 items") was only `MediaCard.Subtitle`, which no landing reads, so it is
//! not here; `title_calls/rows.rs` has it for a title's row.

use std::collections::HashSet;

use serde::Serialize;

use super::address::Resolver;
use super::card::Card;
use super::wire::{CollectionSource, Section, SectionCollectionCard};
use crate::dotnet::is_blank;

pub const SECTION_TYPE: &str = "collection_posters";

/// What a collection's card opens: a server collection in its library, or a personal one and its maker.
#[derive(Clone, Debug, Serialize)]
pub struct CollectionTarget {
    pub id: String,
    pub user_collection: bool,
    pub library_id: Option<String>,
    pub creator_profile_id: Option<String>,
}

/// The collections this client can open (a known source, and a library for a server collection), in the row's order,
/// one per source and id.
pub fn openable(
    collections: Vec<SectionCollectionCard>,
) -> Vec<(CollectionTarget, SectionCollectionCard)> {
    let mut seen = HashSet::new();
    collections
        .into_iter()
        .filter_map(|collection| Some((target(&collection)?, collection)))
        .filter(|(target, _)| seen.insert((target.user_collection, target.id.clone())))
        .collect()
}

/// The cards of the openable ones. With `home`, a server collection stays only when its library is one TV shows the
/// profile; libraries that aren't known yet hold every server collection back.
pub fn cards(
    collections: Vec<SectionCollectionCard>,
    home: bool,
    shown_library_ids: Option<&HashSet<String>>,
    resolver: &Resolver,
) -> Vec<Card> {
    openable(collections)
        .into_iter()
        .filter(|(target, _)| {
            !home
                || target.library_id.as_ref().is_none_or(|library| {
                    shown_library_ids.is_some_and(|shown| shown.contains(library))
                })
        })
        .map(|(target, collection)| card(target, collection, resolver))
        .collect()
}

/// Whether a row has a server collection this client could open: Home then has to know the libraries TV shows.
pub fn hold_server_collections(sections: &[Section]) -> bool {
    let rows = sections
        .iter()
        .filter(|section| section.section_type.as_deref() == Some(SECTION_TYPE));
    rows.flat_map(|section| section.collections.iter().flatten())
        .filter_map(target)
        .any(|target| !target.user_collection)
}

fn target(collection: &SectionCollectionCard) -> Option<CollectionTarget> {
    let user_collection = collection.source? == CollectionSource::User;
    let library_id = library_id(collection.library_id.as_deref()).filter(|_| !user_collection);
    if is_blank(collection.id.as_deref()) || !user_collection && library_id.is_none() {
        return None;
    }
    let creator = collection.creator_profile_id.as_ref();
    Some(CollectionTarget {
        id: collection.id.clone()?,
        user_collection,
        library_id,
        creator_profile_id: creator.filter(|id| !is_blank(Some(id))).cloned(),
    })
}

/// libraryIdInt: a positive number without a sign, in its shortest form.
fn library_id(text: Option<&str>) -> Option<String> {
    let text = text.filter(|text| text.bytes().all(|b| b.is_ascii_digit()))?;
    let id = text.parse::<i64>().ok().filter(|&id| id > 0)?;
    Some(id.to_string())
}

/// The hero shows the collection's title and its backdrop, the poster when it has none; nothing else
/// (SectionCollectionCard.tvMarqueeItem). Content ids never start with "collection:", so no title request can name one.
pub fn card(
    target: CollectionTarget,
    collection: SectionCollectionCard,
    resolver: &Resolver,
) -> Card {
    let source = if target.user_collection {
        "user"
    } else {
        "library"
    };
    let poster = resolver.resolve(collection.poster_url.as_deref());
    let backdrop = resolver.resolve(collection.backdrop_url.as_deref());
    Card {
        content_id: format!("collection:{source}:{}", target.id),
        kind: "collection".to_owned(),
        title: collection.title.unwrap_or_default(),
        backdrop: backdrop.or_else(|| poster.clone()),
        image: poster,
        collection: Some(target),
        ..Card::default()
    }
}
