//! A series' seasons and a season's episodes, for the title page's episode row and the player's next episode.

use serde::Deserialize;

use super::{STILL_WIDTH, in_library};
use crate::api::{Api, ApiError, encoded};
use crate::catalog::address::Resolver;
use crate::catalog::episodes::{self, Episode, Season};
use crate::page_calls::{Query, read_answer};

#[derive(Deserialize)]
pub struct SeasonsArguments {
    pub series_id: String,
    /// The library the series was opened from.
    #[serde(default)]
    pub library_id: Option<String>,
    /// For the title page, which takes them as a page instead of as JSON.
    #[serde(default)]
    pub native: bool,
}

pub fn seasons(api: Api, arguments: &SeasonsArguments) -> Result<Vec<Season>, ApiError> {
    let series = encoded(&arguments.series_id);
    let path = format!("/api/v2/catalog/series/{series}/seasons");
    let body = in_library(arguments.library_id.as_deref(), |library| {
        let mut query = Query(Vec::new());
        query.add("library_id", library);
        query.get(api, &path)
    })?;
    let answer = read_answer(&body)?;
    Ok(episodes::seasons(answer))
}

#[derive(Deserialize)]
pub struct EpisodesArguments {
    pub series_id: String,
    pub season: i64,
    /// As in [`SeasonsArguments`].
    #[serde(default)]
    pub library_id: Option<String>,
    /// As in [`SeasonsArguments`].
    #[serde(default)]
    pub native: bool,
}

pub fn episodes(api: Api, arguments: &EpisodesArguments) -> Result<Vec<Episode>, ApiError> {
    let (series, season) = (encoded(&arguments.series_id), arguments.season);
    let path = format!("/api/v2/catalog/series/{series}/seasons/{season}/episodes");
    let body = in_library(arguments.library_id.as_deref(), |library| {
        let mut query = Query(vec![("still_width", STILL_WIDTH.to_owned())]);
        query.add("library_id", library);
        query.get(api, &path)
    })?;
    let answer = read_answer(&body)?;
    let resolver = Resolver::new(api.server);
    Ok(episodes::episodes(answer, season, &resolver))
}
