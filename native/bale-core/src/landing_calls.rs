//! The reads of the landing pages (Home, a library's Recommended, For You) as calls of `abi_api.rs`: the requests, and
//! the finished page from their answers (`BrowseFeed.LoadHomeAsync`, `LoadForYouAsync`).
//!
//! Every answer has a digest of all the page was built from. The caller sends the digest of the page on screen, and a
//! read that finds the same again builds no cards.

mod library;

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::panic::resume_unwind;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::{Api, ApiError};
use crate::artwork_settings::{self, ArtworkSettings, EpisodeImages, KnownContract};
use crate::catalog::Page;
use crate::catalog::collections::hold_server_collections;
use crate::catalog::rows::{self, DiscoverOptions, Row, SectionsOptions, is_visible_type};
use crate::catalog::wire::{self, Section, SectionCollection, UserLibraries, Wire};
use crate::dotnet::is_blank;

pub use library::library;

/// SectionRowLimits.kt: full sections live on their paged "Explore all" screen.
const ITEM_LIMIT: i64 = 20;

/// The widths pictures are asked for in (`ArtworkWidths`).
#[derive(Hash, Deserialize)]
struct Widths {
    poster: i32,
    backdrop: i32,
    logo: i32,
    still: i32,
}

#[derive(Deserialize)]
pub struct HomeArguments {
    widths: Widths,
    known: KnownArtwork,
    shown: Option<String>,
}

/// What C# last knew of the artwork settings, for when they can't be read now.
#[derive(Deserialize)]
struct KnownArtwork {
    title_art: Option<bool>,
    episode_images: EpisodeImages,
}

#[derive(Deserialize)]
pub struct ForYouArguments {
    widths: Widths,
    shown: Option<String>,
}

pub struct LandingAnswer {
    pub facts: LandingFacts,
    /// None when nothing changed.
    pub page: Option<Page>,
}

#[derive(Serialize)]
pub struct LandingFacts {
    digest: String,
    /// The page on screen is still what the server says.
    unchanged: bool,
    /// Some row could not be read to its end.
    incomplete: bool,
    /// As they were read, for C# to remember; only from Home.
    #[serde(flatten)]
    artwork: Option<ArtworkSettings>,
}

/// The server's `section_item_limit_max`, remembered once read. The inner value is None when it advertises none.
#[derive(Default)]
pub struct KnownItemLimit(Mutex<Option<Option<i64>>>);

pub fn home(
    api: Api,
    contract: &KnownContract,
    item_limit: &KnownItemLimit,
    arguments: &HomeArguments,
) -> Result<LandingAnswer, ApiError> {
    let mut digest = DefaultHasher::new();
    ("landing.home", &arguments.widths).hash(&mut digest);
    let (page, artwork) = std::thread::scope(|scope| {
        let artwork = scope.spawn(|| artwork_settings::read(api, contract));
        let page = home_sections(api, item_limit, &arguments.widths, &mut digest);
        let artwork = artwork.join().unwrap_or_else(|panic| resume_unwind(panic));
        (page, artwork)
    });
    let (sections, shown_library_ids) = page?;
    let artwork = artwork?;

    let known = &arguments.known;
    let show_title_art = artwork.title_art.or(known.title_art).unwrap_or(true);
    let episode_images = match artwork.episode_images {
        EpisodeImages::Unknown => known.episode_images,
        read => read,
    };
    (show_title_art, episode_images).hash(&mut digest);
    let shown = arguments.shown.as_deref();
    let mut answer = finish(&digest, shown, false, || {
        let options = SectionsOptions {
            server: api.server.to_owned(),
            library_id: None,
            media_scope: None,
            show_title_art,
            episode_images,
            logos: HashMap::new(),
            shown_library_ids,
        };
        Ok(rows::from_sections(sections, &options))
    })?;
    answer.facts.artwork = Some(artwork);
    Ok(answer)
}

/// Home's sections, and the libraries TV shows when a row of collections depends on them.
fn home_sections(
    api: Api,
    item_limit: &KnownItemLimit,
    widths: &Widths,
    digest: &mut DefaultHasher,
) -> Result<(Vec<Section>, Option<HashSet<String>>), ApiError> {
    let path = "/api/v2/home/sections";
    let sections = read_sections(api, item_limit, path, widths, digest)?;
    // TvMainShell.kt: Home shows a server collection only once the libraries TV shows are known.
    let libraries = if hold_server_collections(&sections) {
        shown_library_ids(api)?
    } else {
        None
    };
    if let Some(libraries) = &libraries {
        let mut ids: Vec<_> = libraries.iter().collect();
        ids.sort_unstable();
        ids.hash(digest);
    }
    Ok((sections, libraries))
}

/// The libraries TV shows the profile (`BrowseFeed.ShownLibrariesAsync`); None when the list can't be read, which holds
/// server collections back.
fn shown_library_ids(api: Api) -> Result<Option<HashSet<String>>, ApiError> {
    let libraries = api
        .get_bytes("/api/v2/user/libraries", &[])
        .and_then(|answer| read_answer::<UserLibraries>(&answer));
    let libraries = match libraries {
        Err(error) if ends_call(&error) => return Err(error),
        Err(_) => return Ok(None),
        Ok(libraries) => libraries.items.unwrap_or_default(),
    };
    let shown = libraries
        .into_iter()
        .filter(|library| is_visible_type(library.kind.as_deref()))
        .filter_map(|library| library.id)
        .filter(|id| !is_blank(Some(id)));
    Ok(Some(shown.collect()))
}

/// For You: the server's recommendation rows (TvRecommendationsScreen).
pub fn for_you(api: Api, arguments: &ForYouArguments) -> Result<LandingAnswer, ApiError> {
    let query = arguments.widths.query();
    let body = query.get(api, "/api/v2/recommendations/discover")?;
    let mut digest = DefaultHasher::new();
    ("landing.for_you", &arguments.widths, &body).hash(&mut digest);
    finish(&digest, arguments.shown.as_deref(), false, || {
        let options = DiscoverOptions {
            server: api.server.to_owned(),
        };
        Ok(rows::from_recommendations(read_answer(&body)?, &options))
    })
}

/// The answer with this digest. `rows` runs only when the page on screen has another.
fn finish(
    digest: &DefaultHasher,
    shown: Option<&str>,
    incomplete: bool,
    rows: impl FnOnce() -> Result<Vec<Row>, ApiError>,
) -> Result<LandingAnswer, ApiError> {
    let digest = format!("{:016x}", digest.finish());
    let unchanged = shown == Some(digest.as_str());
    let page = if unchanged {
        None
    } else {
        Some(Page::of_rows(rows()?))
    };
    Ok(LandingAnswer {
        facts: LandingFacts {
            digest,
            unchanged,
            incomplete,
            artwork: None,
        },
        page,
    })
}

fn read_sections(
    api: Api,
    item_limit: &KnownItemLimit,
    path: &str,
    widths: &Widths,
    digest: &mut DefaultHasher,
) -> Result<Vec<Section>, ApiError> {
    let mut query = widths.query();
    if let Some(limit) = section_item_limit(api, item_limit)? {
        query.0.push(("item_limit", limit.to_string()));
    }
    let body = query.get(api, path)?;
    body.hash(digest);
    Ok(read_answer::<SectionCollection>(&body)?
        .sections
        .unwrap_or_default())
}

/// SectionApi.kt / SectionRowLimits.kt: Home and library rows share the advertised cap. Older servers reject an
/// unknown `item_limit` parameter, so None must omit it entirely.
fn section_item_limit(api: Api, known: &KnownItemLimit) -> Result<Option<i64>, ApiError> {
    let remembered = *known.0.lock().unwrap_or_else(PoisonError::into_inner);
    let maximum = match remembered {
        Some(maximum) => maximum,
        None => {
            let answer: Value = api.get("/api/v2/home/capabilities", &[])?;
            let maximum = answer.get("section_item_limit_max").and_then(Value::as_i64);
            if !answer.is_null() {
                *known.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(maximum);
            }
            maximum
        }
    };
    Ok(maximum
        .filter(|&maximum| maximum > 0)
        .map(|maximum| maximum.min(ITEM_LIMIT)))
}

/// The errors no part of a call may swallow: the caller renews the login or no longer waits.
fn ends_call(error: &ApiError) -> bool {
    error.is_login_rejected() || matches!(error, ApiError::Stopped)
}

fn read_answer<T: Wire + Default>(body: &[u8]) -> Result<T, ApiError> {
    wire::read(body).map_err(|_| ApiError::Unreadable)
}

struct Query(Vec<(&'static str, String)>);

impl Query {
    fn get(&self, api: Api, path: &str) -> Result<Vec<u8>, ApiError> {
        let query: Vec<_> = self
            .0
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        api.get_bytes(path, &query)
    }
}

impl Widths {
    fn query(&self) -> Query {
        Query(vec![
            ("poster_width", self.poster.to_string()),
            ("backdrop_width", self.backdrop.to_string()),
            ("logo_width", self.logo.to_string()),
            ("still_width", self.still.to_string()),
        ])
    }
}

#[cfg(test)]
mod tests;
