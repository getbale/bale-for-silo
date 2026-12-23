//! The rows under a title that lead away from it: titles like it, and the collections that hold it
//! (`DetailFeed.SimilarAsync`, `CollectionsAsync`). The page of each has one row of posters, or none without a card.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::POSTER_WIDTH;
use crate::api::{Api, ApiError, encoded};
use crate::catalog::Page;
use crate::catalog::address::Resolver;
use crate::catalog::card::Card;
use crate::catalog::collections::{CollectionTarget, SECTION_TYPE, card, openable};
use crate::catalog::rows::{Row, posters};
use crate::catalog::wire::{
    CatalogItem, CatalogPage, ItemCollections, Profiles, SearchCapabilities, SectionCollectionCard,
};
use crate::dotnet::{is_blank, trim_lower};
use crate::page_calls::{ends_call, read_answer, shown_libraries};
use crate::playback_stats::labels::grouped_count;

/// ITEM_COLLECTION_PREVIEW_LIMIT: the titles one collection's preview shows, as the web does.
const PREVIEW_TITLES: usize = 6;

#[derive(Deserialize)]
pub struct SimilarArguments {
    id: String,
}

/// In the server's order, without the title itself.
pub fn similar(api: Api, arguments: &SimilarArguments) -> Result<Page, ApiError> {
    let path = format!("/api/v2/recommendations/similar/{}", encoded(&arguments.id));
    let body = api.get_bytes(&path, &[("limit", "12"), ("poster_width", POSTER_WIDTH)])?;
    let answer: CatalogPage = read_answer(&body)?;
    let mut items = answer.items.unwrap_or_default();
    items.retain(|item| has_id(item) && item.content_id.as_ref() != Some(&arguments.id));
    let cards = distinct_posters(items, &Resolver::new(api.server));
    Ok(page(cards, ""))
}

#[derive(Deserialize)]
pub struct CollectionsArguments {
    id: String,
    #[serde(rename = "type")]
    kind: String,
}

/// What the row says besides its cards (`ItemCollectionsRow`).
#[derive(Serialize)]
pub struct CollectionsRow {
    title: String,
    /// The card of the one collection whose titles the row previews, for Explore all; None when the cards are
    /// collections.
    collection: Option<Value>,
    /// The line under each collection's card, which no page draws yet; empty for a preview.
    captions: Vec<String>,
    /// The type of each library the row's collections open in, by its id.
    library_types: HashMap<String, String>,
}

type Collections = Vec<(CollectionTarget, SectionCollectionCard)>;

/// The collections row of a movie or series, the only ones that ask; None when no collection shows, or when the server
/// doesn't offer the read (loadItemCollectionsRow). One collection with other titles previews some of them; otherwise
/// every collection has its card. When a read fails, the page keeps the row it shows.
pub fn collections(
    api: Api,
    arguments: &CollectionsArguments,
) -> Result<Option<(CollectionsRow, Page)>, ApiError> {
    let kind = trim_lower(Some(&arguments.kind));
    if !matches!(kind.as_deref(), Some("movie" | "series")) || is_blank(Some(&arguments.id)) {
        return Ok(None);
    }
    let capabilities = api.get_bytes("/api/v2/catalog/search/capabilities", &[])?;
    let capabilities: SearchCapabilities = read_answer(&capabilities)?;
    if capabilities.item_collections != Some(true) {
        return Ok(None);
    }
    let (mut collections, preview) = read_collections(api, &arguments.id)?;
    let library_types = keep_shown(api, &mut collections)?;
    if collections.is_empty() {
        return Ok(None);
    }

    let resolver = Resolver::new(api.server);
    let titles = distinct_posters(preview, &resolver);
    if titles.is_empty() {
        return also_in(api, collections, library_types, &resolver).map(Some);
    }
    let (target, collection) = collections.remove(0);
    let collection = card(target, collection, &resolver);
    let row = CollectionsRow {
        title: collection.title.clone(),
        collection: Some(collection.facts()),
        captions: Vec::new(),
        library_types,
    };
    Ok(Some((row, page(titles, ""))))
}

/// The collections holding the title that can be opened, and the titles to preview of the only one.
fn read_collections(api: Api, id: &str) -> Result<(Collections, Vec<CatalogItem>), ApiError> {
    let path = format!("/api/v2/catalog/items/{}/collections", encoded(id));
    let body = api.get_bytes(&path, &[("poster_width", POSTER_WIDTH)])?;
    let ItemCollections {
        items,
        preview_items,
    } = read_answer(&body)?;
    // decodeItemCollectionsV2: both members are required.
    let items = items.ok_or(ApiError::Invalid("The collections read has no items."))?;
    let mut preview = preview_items.ok_or(ApiError::Invalid(
        "The collections read has no preview items.",
    ))?;
    let collections = openable(items);
    if collections.len() != 1 {
        preview.clear();
    }
    preview.retain(has_id);
    preview.truncate(PREVIEW_TITLES);
    Ok((collections, preview))
}

/// Leaves out the server collections of libraries TV doesn't show (those of books), as Home does; personal collections
/// always stay (withTvShownCollections). Gives the types of the libraries that are left.
fn keep_shown(
    api: Api,
    collections: &mut Collections,
) -> Result<HashMap<String, String>, ApiError> {
    if collections.iter().all(|(target, _)| target.user_collection) {
        return Ok(HashMap::new());
    }
    let libraries = shown_libraries(api)?;
    let mut libraries = libraries.ok_or(ApiError::Invalid(
        "The libraries TV shows could not be read.",
    ))?;
    collections.retain(|(target, _)| {
        let library = target.library_id.as_ref();
        library.is_none_or(|id| libraries.contains_key(id))
    });
    libraries.retain(|id, _| {
        let mut targets = collections.iter().map(|(target, _)| target);
        targets.any(|target| target.library_id.as_ref() == Some(id))
    });
    Ok(libraries)
}

/// Every collection under "Also in", never capped. A preview whose titles TV can't open ends here too, so that its
/// collection still can be.
fn also_in(
    api: Api,
    collections: Collections,
    library_types: HashMap<String, String>,
    resolver: &Resolver,
) -> Result<(CollectionsRow, Page), ApiError> {
    let captions = captions(api, &collections)?;
    let cards = collections.into_iter();
    let cards = cards.map(|(target, collection)| Arc::new(card(target, collection, resolver)));
    let row = CollectionsRow {
        title: "Also in".to_owned(),
        collection: None,
        captions,
        library_types,
    };
    Ok((row, page(cards.collect(), SECTION_TYPE)))
}

/// "by Alex" for a collection of another profile, else "3 items" (TvCollectionRow.kt). The profiles are read only for
/// one of another; a maker who has no name there gets no line of their own.
fn captions(api: Api, collections: &Collections) -> Result<Vec<String>, ApiError> {
    let profile = active_profile(api);
    let makers = collections.iter().map(|(target, _)| {
        let maker = target.creator_profile_id.as_ref();
        maker.filter(|&maker| target.user_collection && profile.is_some_and(|me| me != maker))
    });
    let makers: Vec<Option<&String>> = makers.collect();
    let names = if makers.iter().any(Option::is_some) {
        profile_names(api)?
    } else {
        HashMap::new()
    };
    let items = collections
        .iter()
        .map(|(_, collection)| collection.item_count);
    let captions = makers.into_iter().zip(items).map(|(maker, items)| {
        if let Some(name) = maker.and_then(|maker| names.get(maker)) {
            return format!("by {name}");
        }
        let count = items.unwrap_or(0).max(0);
        let noun = if count == 1 { "item" } else { "items" };
        format!("{} {noun}", grouped_count(Some(count)).unwrap_or_default())
    });
    Ok(captions.collect())
}

/// The profile this call is made as.
fn active_profile<'a>(api: Api<'a>) -> Option<&'a str> {
    let mut headers = api.headers.iter();
    let (_, id) = headers.find(|(name, _)| name.eq_ignore_ascii_case("X-Profile-Id"))?;
    Some(id)
}

/// The household's names by profile id; none when they can't be read.
fn profile_names(api: Api) -> Result<HashMap<String, String>, ApiError> {
    let profiles = api
        .get_bytes("/api/v2/profiles", &[])
        .and_then(|answer| read_answer::<Profiles>(&answer));
    let profiles = match profiles {
        Err(error) if ends_call(&error) => return Err(error),
        Err(_) => None,
        Ok(profiles) => profiles.items,
    };
    let names = profiles.into_iter().flatten();
    let names = names.filter_map(|profile| Some((profile.id?, profile.name?)));
    let is_known = |text: &String| !is_blank(Some(text));
    Ok(names
        .filter(|(id, name)| is_known(id) && is_known(name))
        .collect())
}

fn has_id(item: &CatalogItem) -> bool {
    !is_blank(item.content_id.as_deref())
}

/// The cards of the titles TV can open, each title once.
fn distinct_posters(items: Vec<CatalogItem>, resolver: &Resolver) -> Vec<Arc<Card>> {
    let mut seen = HashSet::new();
    let mut cards = posters(items, resolver);
    cards.retain(|card| seen.insert(card.content_id.clone()));
    cards
}

fn page(cards: Vec<Arc<Card>>, section_type: &str) -> Page {
    let mut rows = vec![Row {
        section_type: section_type.to_owned(),
        cards,
        ..Row::default()
    }];
    rows.retain(|row| !row.cards.is_empty());
    Page::of_rows(rows)
}
