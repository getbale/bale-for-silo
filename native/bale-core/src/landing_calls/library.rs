//! A library's Recommended (`BrowseFeed.LoadLibraryRecommendedAsync`; TvLibraryDetailViewModel.kt,
//! LibraryMediaScope.kt): its sections without the featured ones. On a Movies- or Series-scoped page a row that the
//! scope leaves short is refilled from the catalog.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::resume_unwind;
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;

use super::{ITEM_LIMIT, KnownItemLimit, LandingAnswer, finish, read_sections};
use crate::api::{Api, ApiError, encoded};
use crate::artwork_settings::EpisodeImages;
use crate::catalog::collections::SECTION_TYPE as COLLECTIONS;
use crate::catalog::rows::{self, SectionsOptions};
use crate::catalog::wire::{CatalogPage, Section};
use crate::catalog_browse::in_media_scope;
use crate::dotnet::is_blank;
use crate::page_calls::{Widths, ends_call, read_answer};

/// Rows refilled at once.
const REFILLS: usize = 3;
/// LibraryMediaScope.kt bounds each refill to eight sequential catalog pages (SectionApi.kt: 50 items).
const PAGES: usize = 8;
const PAGE_ITEMS: &str = "50";
/// The most titles a scoped row collects.
const MOST_ITEMS: i64 = 100;

#[derive(Deserialize)]
pub struct LibraryArguments {
    widths: Widths,
    library_id: String,
    /// "movie", "series" or absent.
    media_scope: Option<String>,
    shown: Option<String>,
}

pub fn library(
    api: Api,
    item_limit: &KnownItemLimit,
    arguments: &LibraryArguments,
) -> Result<LandingAnswer, ApiError> {
    let (widths, library_id) = (&arguments.widths, arguments.library_id.as_str());
    let media_scope = arguments.media_scope.as_deref();
    let mut digest = DefaultHasher::new();
    ("landing.library", widths, library_id, media_scope).hash(&mut digest);
    let path = format!("/api/v2/library/{}/sections", encoded(library_id));
    let mut sections = read_sections(api, item_limit, &path, widths, &mut digest)?;
    // A row of collections is never a hero, so a featured flag on one is ignored.
    sections.retain(|section| section.featured != Some(true) || is_collections(section));

    let mut incomplete = false;
    if let Some(scope) = media_scope {
        let source = ScopedSource {
            api,
            widths,
            library_id,
            scope,
        };
        let mut refills = Vec::new();
        for section in &mut sections {
            // It has no titles to scope.
            if is_collections(section) {
                continue;
            }
            match apply_scope(section, scope) {
                Scoped::Whole => {}
                Scoped::Cut => incomplete = true,
                Scoped::Short { target } => refills.push(Refill {
                    section,
                    target,
                    incomplete: true,
                    digest: 0,
                }),
            }
        }
        source.refill_all(&mut refills)?;
        for refill in &refills {
            incomplete |= refill.incomplete;
            (refill.incomplete, refill.digest).hash(&mut digest);
        }
    }
    finish(&digest, arguments.shown.as_deref(), incomplete, || {
        let options = SectionsOptions {
            server: api.server.to_owned(),
            library_id: Some(library_id.to_owned()),
            media_scope: arguments.media_scope.clone(),
            show_title_art: true,
            episode_images: EpisodeImages::Unknown,
            logos: HashMap::new(),
            shown_library_ids: None,
        };
        let rows = rows::from_sections(sections, &options);
        Ok(rows::recommended(rows, media_scope))
    })
}

fn is_collections(section: &Section) -> bool {
    section.section_type.as_deref() == Some(COLLECTIONS)
}

/// What a row still needs once only the scope's titles are left in it.
enum Scoped {
    Whole,
    /// It may lack titles, but can't be refilled.
    Cut,
    /// It needs this many titles.
    Short {
        target: usize,
    },
}

/// Leaves only the scope's titles in a row. It then reports no total and no limit, as the server's count every type.
fn apply_scope(section: &mut Section, scope: &str) -> Scoped {
    let limit = section.item_limit.take().filter(|&limit| limit > 0);
    let total = section.total_count.take().unwrap_or(0);
    let items = section.items.get_or_insert_default();
    let sent = items.len() as i64;
    items.retain(|item| in_media_scope(Some(scope), item.kind.as_deref()));
    // A full inline window cannot prove the source is exhausted.
    let target = limit.unwrap_or(sent.max(ITEM_LIMIT)).min(MOST_ITEMS) as usize;
    if items.len() >= target {
        items.truncate(target);
        return Scoped::Whole;
    }
    if total <= sent && limit.is_some_and(|limit| sent < limit) {
        return Scoped::Whole;
    }
    // Catalog sections use the admin definition, not profile overrides.
    if section.customized == Some(true) || section.is_custom == Some(true) {
        return Scoped::Cut;
    }
    Scoped::Short { target }
}

/// A row that needs titles from the catalog, and how that ended.
struct Refill<'a> {
    section: &'a mut Section,
    target: usize,
    /// It may still lack titles.
    incomplete: bool,
    /// Of the pages it was filled from.
    digest: u64,
}

/// Where the titles of a scoped library come from.
#[derive(Clone, Copy)]
struct ScopedSource<'a> {
    api: Api<'a>,
    widths: &'a Widths,
    library_id: &'a str,
    scope: &'a str,
}

impl ScopedSource<'_> {
    /// Refills the rows, [`REFILLS`] at a time.
    fn refill_all(self, refills: &mut [Refill]) -> Result<(), ApiError> {
        let workers = refills.len().min(REFILLS);
        let waiting = Mutex::new(refills.iter_mut());
        let next = || {
            let mut waiting = waiting.lock().unwrap_or_else(PoisonError::into_inner);
            waiting.next()
        };
        let work = || -> Result<(), ApiError> {
            while let Some(refill) = next() {
                if let Err(error) = self.refill(refill) {
                    // The call has failed: the rows still waiting need not start.
                    while next().is_some() {}
                    return Err(error);
                }
            }
            Ok(())
        };
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
            workers
                .into_iter()
                .try_for_each(|worker| worker.join().unwrap_or_else(|panic| resume_unwind(panic)))
        })
    }

    /// Reads the row's source until it has enough titles. The titles the section came with lead and keep their richer
    /// progress. A failure keeps what is there.
    fn refill(self, refill: &mut Refill) -> Result<(), ApiError> {
        let items = refill.section.items.get_or_insert_default();
        let mut ids = HashSet::new();
        items.retain(|item| ids.insert(item.content_id.clone()));
        let section_id = refill.section.id.as_deref().unwrap_or_default();
        let mut digest = DefaultHasher::new();
        let mut cursors = HashSet::new();
        let mut cursor = None;
        for _ in 0..PAGES {
            let page = match self.page(section_id, cursor.as_deref(), &mut digest) {
                Err(error) if ends_call(&error) => return Err(error),
                Err(_) | Ok(None) => break,
                Ok(Some(page)) => page,
            };
            let found = page.items.unwrap_or_default();
            let was_empty = found.is_empty();
            items.extend(found.into_iter().filter(|item| {
                in_media_scope(Some(self.scope), item.kind.as_deref())
                    && ids.insert(item.content_id.clone())
            }));
            let position = page.page.unwrap_or_default();
            if items.len() >= refill.target || position.has_more != Some(true) {
                refill.incomplete = false;
                break;
            }
            cursor = position.next_cursor.filter(|next| !is_blank(Some(next)));
            let is_new = cursor
                .as_ref()
                .is_some_and(|next| cursors.insert(next.clone()));
            if was_empty || !is_new {
                break;
            }
        }
        items.truncate(refill.target);
        refill.digest = digest.finish();
        Ok(())
    }

    /// One page of the row's source; None when the server sends nothing. The query never names the scope: a type in it
    /// would change which titles the row has.
    fn page(
        self,
        section_id: &str,
        cursor: Option<&str>,
        digest: &mut DefaultHasher,
    ) -> Result<Option<CatalogPage>, ApiError> {
        let mut query = self.widths.query();
        query.0.extend([
            ("source", "section".to_owned()),
            ("scope", "library".to_owned()),
            ("library_id", self.library_id.to_owned()),
            ("section_id", section_id.to_owned()),
            ("limit", PAGE_ITEMS.to_owned()),
        ]);
        let cursor = cursor.map(|cursor| ("cursor", cursor.to_owned()));
        query.0.extend(cursor);
        let body = query.get(self.api, "/api/v2/catalog")?;
        body.hash(digest);
        if body.is_empty() {
            return Ok(None);
        }
        read_answer(&body).map(Some)
    }
}

#[cfg(test)]
mod tests;
