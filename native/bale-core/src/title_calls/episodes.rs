//! A series' seasons and a season's episodes, for the title page's episode row and the player's next episode.

use serde::Deserialize;

use super::STILL_WIDTH;
use crate::api::{Api, ApiError, encoded};
use crate::catalog::address::Resolver;
use crate::catalog::episodes::{self, Episode, Season};
use crate::page_calls::read_answer;

#[derive(Deserialize)]
pub struct SeasonsArguments {
    pub series_id: String,
    /// For the title page, which takes them as a page instead of as JSON.
    #[serde(default)]
    pub native: bool,
}

pub fn seasons(api: Api, arguments: &SeasonsArguments) -> Result<Vec<Season>, ApiError> {
    let series = encoded(&arguments.series_id);
    let path = format!("/api/v2/catalog/series/{series}/seasons");
    let answer = read_answer(&api.get_bytes(&path, &[])?)?;
    Ok(episodes::seasons(answer))
}

#[derive(Deserialize)]
pub struct EpisodesArguments {
    pub series_id: String,
    pub season: i64,
    /// As in [`SeasonsArguments`].
    #[serde(default)]
    pub native: bool,
}

pub fn episodes(api: Api, arguments: &EpisodesArguments) -> Result<Vec<Episode>, ApiError> {
    let (series, season) = (encoded(&arguments.series_id), arguments.season);
    let path = format!("/api/v2/catalog/series/{series}/seasons/{season}/episodes");
    let answer = read_answer(&api.get_bytes(&path, &[("still_width", STILL_WIDTH)])?)?;
    let resolver = Resolver::new(api.server);
    Ok(episodes::episodes(answer, season, &resolver))
}
