//! What a title's page reads and changes, as calls of `abi_api.rs` (`DetailFeed`).

mod episodes;
mod memory;
mod rows;
mod state;
mod writes;

use serde::Deserialize;

use crate::api::{Api, ApiError, encoded};
use crate::catalog::title::Title;
use crate::layout_tokens::{self, LayoutPlatform};
use crate::page_calls::Query;

pub use episodes::{EpisodesArguments, SeasonsArguments, episodes, season_episodes, seasons};
pub use memory::{TitleMemory, Write};
pub use rows::{CollectionsArguments, CollectionsRow, SimilarArguments, collections, similar};
pub use state::StateArguments;
pub use writes::{
    FavoriteArguments, FlagArguments, TrackChoiceArguments, TrackKind, choose_track, is_favorite,
    set_flag,
};

// Device pixels on a 1080p TV: the 325-wide logo, 100 dp cast photos, 180 dp stills, 130 dp posters.
const LOGO_WIDTH: &str = "650";
const PHOTO_WIDTH: &str = "200";
const STILL_WIDTH: &str = "360";
const POSTER_WIDTH: &str = "260";

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct TitleArguments {
    id: String,
    /// The library the title was opened from; none for one opened from anywhere else. A server set to do so then lists
    /// only that library's files (`catalog.scope_versions_to_library`).
    #[serde(default)]
    library_id: Option<String>,
    backdrop_width: i32,
}

impl TitleArguments {
    /// The title as its page shows it, on a picture of 1080 lines.
    pub fn for_page(id: String, library_id: Option<String>) -> Self {
        Self {
            id,
            library_id,
            backdrop_width: page_backdrop_width(),
        }
    }
}

fn page_backdrop_width() -> i32 {
    let tokens = layout_tokens::compute(LayoutPlatform::XBOX);
    tokens.map_or(1920, |tokens| (tokens.backdrop_width * 2.0).ceil() as i32)
}

/// The title with all its page shows but the episodes and the rows of other titles.
pub fn title(api: Api, arguments: &TitleArguments) -> Result<Title, ApiError> {
    let library = arguments.library_id.as_deref();
    let title = read_title(api, arguments, library);
    let is_elsewhere = match &title {
        // An episode of the library's series may have its files in another library only. It plays, so its page lists them
        // (ItemDetailViewModel.swift, Apple 7bb5181b).
        Ok(title) => !title.plays_episodes() && title.versions().is_empty(),
        Err(error) => is_missing(error),
    };
    if library.is_some() && is_elsewhere {
        return read_title(api, arguments, None);
    }
    title
}

/// A read for a page opened from `library`; what is missing there is read as opened from anywhere.
fn in_library<T>(
    library: Option<&str>,
    read: impl Fn(Option<&str>) -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    match read(library) {
        Err(error) if library.is_some() && is_missing(&error) => read(None),
        answer => answer,
    }
}

/// A collection's titles can live in other libraries than its own, where servers from before December 2026 (silo-server
/// 48a1a2537) don't find them.
fn is_missing(error: &ApiError) -> bool {
    matches!(error, ApiError::Refused(refusal) if refusal.status == 404)
}

fn read_title(
    api: Api,
    arguments: &TitleArguments,
    library: Option<&str>,
) -> Result<Title, ApiError> {
    let path = format!("/api/v2/catalog/items/{}", encoded(&arguments.id));
    let mut query = Query(vec![
        ("backdrop_width", arguments.backdrop_width.to_string()),
        ("logo_width", LOGO_WIDTH.to_owned()),
        ("photo_width", PHOTO_WIDTH.to_owned()),
        ("still_width", STILL_WIDTH.to_owned()),
    ]);
    query.add("library_id", library);
    let body = query.get(api, &path)?;
    if body.is_empty() {
        return Err(ApiError::Invalid("The server returned no title."));
    }
    Title::read(&body, api.server).map_err(|_| ApiError::Unreadable)
}

#[cfg(test)]
mod tests;
