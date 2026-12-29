//! The reads of the grid pages (Explore all, a library's Browse, History, the saved lists, a Collection), of Search and
//! of the Person page as calls.
//!
//! A grid is read page by page. What the next read needs to know of the ones before is in `next`, which the caller hands
//! back unchanged.

mod collections;
mod facets;
mod filter;
mod people;
mod person;
mod read;
#[cfg(feature = "debug-probes")]
mod sample;
mod source;

use std::collections::{BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash};

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError};
use crate::catalog::grid;
use crate::catalog::landing::Landing;
use crate::catalog::wire::{CatalogItem, CatalogPage, PagePosition};
use crate::dotnet::is_blank;
use crate::page_calls::{Widths, digest_text, read_answer};

pub use collections::{collections, library_shelves};
pub use facets::{FacetArguments, Facets, facets};
pub use filter::Filter;
pub use people::{FoundPerson, SearchArguments, person_named, search};
pub use person::{Profile, library_types, media_types, profile};
pub use read::{Cards, read};
#[cfg(feature = "debug-probes")]
pub use sample::sample_titles;
pub use source::{Browse, PersonalList, Source};

#[cfg(test)]
#[derive(Deserialize)]
pub struct PageArguments {
    widths: Widths,
    source: Source,
    /// The `next` of the page before; absent for the first page.
    after: Option<Continuation>,
    shown: Option<String>,
}

/// Where a grid goes on. It belongs to the query and the widths it came from.
#[derive(Clone, Serialize, Deserialize)]
struct Continuation {
    cursor: String,
    /// Every cursor so far: a server that repeats one would have the grid read forever.
    seen: BTreeSet<String>,
    /// History's titles so far: it lists a title once per watch.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    ids: BTreeSet<String>,
    query: String,
}

pub struct GridAnswer {
    pub facts: GridFacts,
    /// None when nothing changed.
    pub page: Option<Landing>,
}

#[derive(Serialize)]
pub struct GridFacts {
    next: Option<Continuation>,
    /// Of the whole query, or of this page when the server doesn't say; None for a library that doesn't say.
    total: Option<i64>,
    total_exact: bool,
    /// Of the whole query, only when the server says it: bale-app's.
    #[serde(skip)]
    total_said: Option<i64>,
    /// Whether a library's empty first page has titles behind its filter. Only bale-app reads a library.
    #[serde(skip)]
    library_has_items: Option<bool>,
    digest: String,
    /// The page on screen is still what the server says.
    unchanged: bool,
}

#[cfg(test)]
pub fn page(api: Api, arguments: &PageArguments) -> Result<GridAnswer, ApiError> {
    let shown = arguments.shown.as_deref();
    let after = arguments.after.clone();
    cards_page(api, &arguments.source, &arguments.widths, after, shown)
}

/// One page of cards. Reads on while a page has no card to show, as an empty grid can't ask for more.
fn cards_page(
    api: Api,
    source: &Source,
    widths: &Widths,
    after: Option<Continuation>,
    shown: Option<&str>,
) -> Result<GridAnswer, ApiError> {
    let query = query_of(source, widths);
    let is_first = after.is_none();
    let (mut cursor, mut seen, mut ids) = match after {
        Some(after) if after.query != query => return Err(ApiError::OtherQuery),
        Some(after) => (Some(after.cursor), after.seen, after.ids),
        None => (None, BTreeSet::new(), BTreeSet::new()),
    };
    let mut digest = DefaultHasher::new();
    ("grid.page", &query, &ids).hash(&mut digest);
    loop {
        let body = source.read(api, widths, cursor.as_deref())?;
        body.hash(&mut digest);
        let answer: CatalogPage = read_answer(&body)?;
        let mut items = answer.items.unwrap_or_default();
        let found = !items.is_empty();
        cursor = next_cursor(source, answer.page.unwrap_or_default(), found, &mut seen)?;
        items.retain(|item| source.shows(item));
        if source.is_history() {
            items.retain(|item| {
                let id = item.content_id.as_ref();
                id.is_some_and(|id| !is_blank(Some(id)) && ids.insert(id.clone()))
            });
        }
        if items.is_empty() && cursor.is_some() {
            continue;
        }

        let mut library_has_items = None;
        if let Source::Browse(browse) = source
            && is_first
            && items.is_empty()
        {
            library_has_items = Some(browse.has_items(api, found)?);
        }
        let (total, total_exact) = match source {
            Source::Browse(_) => (answer.total, answer.total.is_some()),
            Source::History {} => (Some(items.len() as i64), false),
            _ => (
                answer.total.or(Some(items.len() as i64)),
                answer.total_exact == Some(true),
            ),
        };
        let digest = digest_text(&digest);
        let unchanged = shown == Some(&*digest);
        return Ok(GridAnswer {
            page: (!unchanged).then(|| cards(items, source, api.server)),
            facts: GridFacts {
                next: cursor.map(|cursor| Continuation {
                    cursor,
                    seen,
                    ids,
                    query,
                }),
                total,
                total_exact,
                total_said: answer.total,
                library_has_items,
                digest,
                unchanged,
            },
        });
    }
}

/// Names a query and its widths.
fn query_of(source: &Source, widths: &Widths) -> String {
    let mut hasher = DefaultHasher::new();
    (source, widths).hash(&mut hasher);
    digest_text(&hasher)
}

/// The cursor of the page after this one, None at the end. CatalogV2Api.kt rejects a missing or repeated one, rather
/// than looping.
fn next_cursor(
    source: &Source,
    position: PagePosition,
    found: bool,
    seen: &mut BTreeSet<String>,
) -> Result<Option<String>, ApiError> {
    let invalid = if source.is_history() {
        ApiError::Invalid("Invalid history continuation.")
    } else {
        ApiError::Invalid("Invalid catalog continuation.")
    };
    let has_more = position.has_more == Some(true);
    let next = position.next_cursor.filter(|next| !is_blank(Some(next)));
    // History's pages may be empty, but its last one names no cursor. Any other query ends with an empty page.
    if source.is_history() && !has_more && next.is_some() {
        return Err(invalid);
    }
    if !has_more || !found && !source.is_history() {
        return Ok(None);
    }
    match next {
        Some(next) if seen.insert(next.clone()) => Ok(Some(next)),
        _ => Err(invalid),
    }
}

/// The page's cards, each title once.
fn cards(mut items: Vec<CatalogItem>, source: &Source, server: &str) -> Landing {
    let mut ids = HashSet::new();
    items.retain(|item| ids.insert(item.content_id.clone().unwrap_or_default()));
    if source.is_history() {
        items = items.into_iter().map(grid::history_item).collect();
    }
    grid::page(items, server, source.has_own_episode_titles())
}

#[cfg(test)]
pub mod tests;
