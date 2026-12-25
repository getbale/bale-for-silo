//! A series' seasons and a season's episodes, for the title page's episode row and the player's next episode.

use std::panic::resume_unwind;
use std::sync::Arc;

use serde::Deserialize;

use super::{STILL_WIDTH, in_library};
use crate::api::{Api, ApiError, encoded};
use crate::catalog::SeasonEpisodes;
use crate::catalog::address::Resolver;
use crate::catalog::episode_gaps::{EpisodeGap, episode_gaps};
use crate::catalog::episodes::{self, Episode, Season};
use crate::page_calls::{Query, read_answer, unless_ended};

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
    /// The season's own id, by which the server names its episodes without a file. Only the title page shows those.
    #[serde(default)]
    pub season_id: Option<String>,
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

/// A season's episodes for the title page, and at the same time those without a file. A server that can't name them says so
/// by a failure, and one whose administrator has turned them off by an empty list.
pub fn season_episodes(
    api: Api,
    arguments: &EpisodesArguments,
) -> Result<SeasonEpisodes, ApiError> {
    let (episodes, gaps) = std::thread::scope(|scope| {
        let gaps = scope.spawn(|| gaps(api, arguments));
        let episodes = episodes(api, arguments);
        let gaps = gaps.join().unwrap_or_else(|panic| resume_unwind(panic));
        (episodes, gaps)
    });
    // The caller renews the login for a rejected one, so that error goes before any other.
    let gaps = unless_ended(gaps)?.unwrap_or_default();
    Ok(SeasonEpisodes {
        episodes: episodes?.into_iter().map(Arc::new).collect(),
        gaps: gaps.into_iter().map(Arc::new).collect(),
    })
}

fn gaps(api: Api, arguments: &EpisodesArguments) -> Result<Vec<EpisodeGap>, ApiError> {
    let Some(season) = arguments.season_id.as_deref().filter(|id| !id.is_empty()) else {
        return Ok(Vec::new());
    };
    let path = format!(
        "/api/v2/catalog/items/{}/unavailable-episodes",
        encoded(season)
    );
    let mut query = Query(vec![("still_width", STILL_WIDTH.to_owned())]);
    query.add("library_id", arguments.library_id.as_deref());
    let answer = read_answer(&query.get(api, &path)?)?;
    Ok(episode_gaps(answer, &Resolver::new(api.server)))
}
