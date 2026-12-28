//! The reads of the landing pages (Home, a library's Recommended, For You) as calls of `abi_api.rs`: the requests, and
//! the finished page from their answers (in C#: `LandingLoaderReference`).
//!
//! Every answer has a digest of all the page was built from. The caller sends the digest of the page on screen, and a
//! read that finds the same again builds no cards.

mod early;
mod library;

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash};
use std::panic::resume_unwind;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::{Api, ApiError, encoded};
use crate::artwork_settings::{self, ArtworkSettings, KnownContract};
use crate::catalog::collections::hold_server_collections;
use crate::catalog::landing::Landing;
use crate::catalog::rows::{self, DiscoverOptions, Row, SectionsOptions};
use crate::catalog::wire::{Section, SectionCollection};
use crate::page_calls::{Widths, digest_text, read_answer, shown_libraries};
use crate::session_memory::Memory;

pub use early::{open_connections, read_badges_early, read_home_early};
pub use library::{LibraryArguments, library};

/// SectionRowLimits.kt: full sections live on their paged "Explore all" screen.
const ITEM_LIMIT: i64 = 20;

#[derive(Debug, PartialEq, Deserialize)]
pub struct HomeArguments {
    pub widths: Widths,
    /// What was last known of the artwork settings, for when they can't be read now.
    pub known: ArtworkSettings,
    /// The digest of the page on screen.
    pub shown: Option<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct ForYouArguments {
    pub widths: Widths,
    pub shown: Option<String>,
}

#[derive(Debug)]
pub struct LandingAnswer {
    pub facts: LandingFacts,
    /// None when nothing changed.
    pub page: Option<Landing>,
}

#[cfg(any(test, feature = "debug-probes"))]
impl LandingAnswer {
    /// Of a server with nothing to show.
    pub fn empty() -> Self {
        Self {
            facts: LandingFacts {
                digest: String::new(),
                unchanged: false,
                incomplete: false,
                artwork: None,
            },
            page: Some(Landing::of_rows(Vec::new())),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LandingFacts {
    pub digest: String,
    /// The page on screen is still what the server says.
    pub unchanged: bool,
    /// Some row could not be read to its end.
    pub incomplete: bool,
    /// As they were read, for the caller to remember; only from Home.
    #[serde(flatten)]
    pub artwork: Option<ArtworkSettings>,
}

/// The server's `section_item_limit_max`: how many cards a row may have at most. 0: the server has no such limit, and refuses
/// the parameter.
#[derive(Default)]
pub struct KnownItemLimit(Mutex<ItemLimits>);

#[derive(Clone, Copy, Default)]
struct ItemLimits {
    /// What the server said to this login.
    said: Option<i64>,
    /// What it said to an earlier one, kept on this device.
    kept: Option<i64>,
}

impl KnownItemLimit {
    fn limits(&self) -> MutexGuard<'_, ItemLimits> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The server said this to an earlier login. Until it says something to this one, rows are asked for with it.
    pub fn expect(&self, kept: Option<i64>) {
        self.limits().kept = kept;
    }

    /// None: this login hasn't asked yet.
    pub fn said(&self) -> Option<i64> {
        self.limits().said
    }
}

/// What the server says for Home. The page is made of it for the caller, who knows what is on screen.
pub struct HomeRead {
    sections: Vec<Section>,
    /// The libraries TV shows, when a row of collections depends on them.
    shown_library_ids: Option<HashSet<String>>,
    artwork: ArtworkSettings,
    digest: DefaultHasher,
}

pub fn home(
    api: Api,
    contract: &KnownContract,
    item_limit: &KnownItemLimit,
    arguments: &HomeArguments,
) -> Result<LandingAnswer, ApiError> {
    read_home(api, contract, item_limit, &arguments.widths)?.page(api, arguments)
}

fn read_home(
    api: Api,
    contract: &KnownContract,
    item_limit: &KnownItemLimit,
    widths: &Widths,
) -> Result<HomeRead, ApiError> {
    let mut digest = DefaultHasher::new();
    ("landing.home", widths).hash(&mut digest);
    let (page, artwork) = std::thread::scope(|scope| {
        let artwork = scope.spawn(|| artwork_settings::read(api, contract));
        let page = home_sections(api, item_limit, widths, &mut digest);
        let artwork = artwork.join().unwrap_or_else(|panic| resume_unwind(panic));
        (page, artwork)
    });
    let (sections, shown_library_ids) = page?;
    Ok(HomeRead {
        sections,
        shown_library_ids,
        artwork: artwork?,
        digest,
    })
}

impl HomeRead {
    fn page(self, api: Api, arguments: &HomeArguments) -> Result<LandingAnswer, ApiError> {
        let shown_settings = self.artwork.or(arguments.known);
        let show_title_art = shown_settings.title_art.unwrap_or(true);
        let episode_images = shown_settings.episode_images;
        let mut digest = self.digest;
        (show_title_art, episode_images).hash(&mut digest);
        let shown = arguments.shown.as_deref();
        let mut answer = finish(&digest, shown, false, || {
            let options = SectionsOptions {
                server: api.server.to_owned(),
                library_id: None,
                media_scope: None,
                show_title_art,
                episode_images,
                shown_library_ids: self.shown_library_ids,
            };
            Ok(rows::from_sections(self.sections, &options))
        })?;
        answer.facts.artwork = Some(self.artwork);
        Ok(answer)
    }
}

/// [`home`] for a page of native/bale-app: with the answer that was asked for [early](read_home_early), when there is one.
/// What it says of its rows is kept for Customize Home.
pub fn home_for_a_page(
    api: Api,
    memory: &Memory,
    arguments: &HomeArguments,
) -> Result<LandingAnswer, ApiError> {
    let viewer = memory.settings.viewer();
    let (contract, limit) = (&memory.settings_contract, &memory.item_limit);
    let early = memory.early_home.take(api.stop);
    // A failure from before Home was there may be old: an Xbox that wakes up can take a moment to be connected.
    let early = early.filter(|early| early.was_awaited || early.answer.is_ok());
    let read = match early {
        Some(early) => early.answer,
        None => read_home(api, contract, limit, &arguments.widths),
    };
    let answer = read?.page(api, arguments)?;
    if let Some(page) = &answer.page
        && !api.stop.is_stopped()
    {
        memory.home_previews.keep(viewer, page);
    }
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
    let libraries: Option<HashSet<String>> = if hold_server_collections(&sections) {
        shown_libraries(api)?.map(|libraries| libraries.into_keys().collect())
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

#[derive(Debug, PartialEq, Deserialize)]
pub struct DismissArguments {
    /// Which of Home's rows it is in: "continue_watching" or "next_up".
    pub surface: String,
    pub id: String,
    /// The progress stamp or the series that the viewer saw when they dismissed it.
    pub body: Value,
}

/// Takes a title out of Home's progress rows.
pub fn dismiss(api: Api, arguments: &DismissArguments) -> Result<(), ApiError> {
    let (surface, id) = (encoded(&arguments.surface), encoded(&arguments.id));
    let path = format!("/api/v2/home/dismissals/{surface}/{id}");
    api.put(&path, arguments.body.to_string().as_bytes())
}

/// The answer with this digest. `rows` runs only when the page on screen has another.
fn finish(
    digest: &DefaultHasher,
    shown: Option<&str>,
    incomplete: bool,
    rows: impl FnOnce() -> Result<Vec<Row>, ApiError>,
) -> Result<LandingAnswer, ApiError> {
    let digest = digest_text(digest);
    let unchanged = shown == Some(digest.as_str());
    let page = if unchanged {
        None
    } else {
        Some(Landing::of_rows(rows()?))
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
    let limits = *item_limit.limits();
    let body = match (limits.said, limits.kept) {
        (None, Some(kept)) => sections_as_kept(api, item_limit, path, widths, kept)?,
        _ => ask_sections(api, path, widths, section_item_limit(api, item_limit)?)?,
    };
    body.hash(digest);
    Ok(read_answer::<SectionCollection>(&body)?
        .sections
        .unwrap_or_default())
}

/// The rows by the limit of an earlier login, so that they don't wait for the server to say it again. It is asked beside them,
/// and when it is another one, the rows are asked for once more.
fn sections_as_kept(
    api: Api,
    item_limit: &KnownItemLimit,
    path: &str,
    widths: &Widths,
    kept: i64,
) -> Result<Vec<u8>, ApiError> {
    let (limit, sections) = std::thread::scope(|scope| {
        let limit = scope.spawn(|| section_item_limit(api, item_limit));
        let sections = ask_sections(api, path, widths, kept);
        let limit = limit.join().unwrap_or_else(|panic| resume_unwind(panic));
        (limit, sections)
    });
    match limit {
        Ok(limit) if cards(limit) != cards(kept) => ask_sections(api, path, widths, limit),
        _ => sections,
    }
}

/// SectionApi.kt / SectionRowLimits.kt: Home and library rows share the advertised cap. Older servers reject an
/// unknown `item_limit` parameter, so without one it is left out entirely.
fn ask_sections(api: Api, path: &str, widths: &Widths, limit: i64) -> Result<Vec<u8>, ApiError> {
    let mut query = widths.query();
    if let Some(cards) = cards(limit) {
        query.0.push(("item_limit", cards.to_string()));
    }
    query.get(api, path)
}

/// How many cards of a row are asked for.
fn cards(limit: i64) -> Option<i64> {
    (limit > 0).then(|| limit.min(ITEM_LIMIT))
}

/// Asks once for each login.
fn section_item_limit(api: Api, known: &KnownItemLimit) -> Result<i64, ApiError> {
    if let Some(said) = known.said() {
        return Ok(said);
    }
    let answer: Value = api.get("/api/v2/home/capabilities", &[])?;
    let maximum = answer.get("section_item_limit_max").and_then(Value::as_i64);
    let maximum = maximum.unwrap_or_default();
    if !answer.is_null() {
        known.limits().said = Some(maximum);
    }
    Ok(maximum)
}

#[cfg(test)]
pub mod tests;
