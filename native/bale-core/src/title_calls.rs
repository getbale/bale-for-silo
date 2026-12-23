//! What a title's page reads and changes, as calls of `abi_api.rs` (`DetailFeed`).

mod episodes;
mod rows;
mod state;
mod writes;

use serde::Deserialize;

use crate::api::{Api, ApiError, encoded};
use crate::catalog::title::Title;

pub use episodes::{EpisodesArguments, SeasonsArguments, episodes, seasons};
pub use rows::{collections, similar};
pub use state::{StateFacts, state};
pub use writes::{choose_track, is_favorite, set_flag};

// Device pixels on a 1080p TV: the 325-wide logo, 100 dp cast photos, 180 dp stills, 130 dp posters.
const LOGO_WIDTH: &str = "650";
const PHOTO_WIDTH: &str = "200";
const STILL_WIDTH: &str = "360";
const POSTER_WIDTH: &str = "260";

#[derive(Deserialize)]
pub struct TitleArguments {
    id: String,
    backdrop_width: i32,
}

/// The title with all its page shows but the episodes and the rows of other titles.
pub fn title(api: Api, arguments: &TitleArguments) -> Result<Title, ApiError> {
    let path = format!("/api/v2/catalog/items/{}", encoded(&arguments.id));
    let widths = [
        ("backdrop_width", &*arguments.backdrop_width.to_string()),
        ("logo_width", LOGO_WIDTH),
        ("photo_width", PHOTO_WIDTH),
        ("still_width", STILL_WIDTH),
    ];
    let body = api.get_bytes(&path, &widths)?;
    if body.is_empty() {
        return Err(ApiError::Invalid("The server returned no title."));
    }
    Title::read(&body, api.server).map_err(|_| ApiError::Unreadable)
}

#[cfg(test)]
mod tests;
