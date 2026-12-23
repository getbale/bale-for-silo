//! A series' seasons and a season's episodes, for the title page's episode row and the player's next episode.

use serde::{Deserialize, Serialize};

use super::STILL_WIDTH;
use crate::api::{Api, ApiError, encoded};
use crate::catalog::address::{Address, Resolver};
use crate::catalog::title::{resume_position, season_name};
use crate::catalog::wire::{self, Date};
use crate::dotnet::{is_blank, ordinal_cmp};
use crate::page_calls::read_answer;

#[derive(Deserialize)]
pub struct SeasonsArguments {
    series_id: String,
}

/// Serializes as C# reads it (`SeasonChoice`).
#[derive(Serialize)]
pub struct Season {
    number: i64,
    title: String,
    episode_count: i64,
    content_id: String,
    played: bool,
    is_specials: bool,
    tab: Tab,
}

/// The season's tab over its episodes (`RustSeasonTab`).
#[derive(Serialize)]
struct Tab {
    name: String,
    /// "4 left" on a started season, else "13 episodes".
    count: String,
    /// The watched share of a started season.
    watched: f64,
    /// The count as Narrator says it: "4 episodes left".
    accessible_count: String,
}

/// Specials first, then by number, as the server, the web and the other Silo clients list them (CatalogModels.kt
/// sortedForDisplay).
pub fn seasons(api: Api, arguments: &SeasonsArguments) -> Result<Vec<Season>, ApiError> {
    let series = encoded(&arguments.series_id);
    let path = format!("/api/v2/catalog/series/{series}/seasons");
    let answer: wire::Seasons = read_answer(&api.get_bytes(&path, &[])?)?;
    let seasons = answer.items.into_iter().flatten();
    let mut seasons: Vec<Season> = seasons.filter_map(season).collect();
    seasons.sort_by(|a, b| {
        (b.is_specials.cmp(&a.is_specials))
            .then(a.number.cmp(&b.number))
            .then_with(|| ordinal_cmp(Some(&a.content_id), Some(&b.content_id)))
    });
    Ok(seasons)
}

/// None for one without a number: nothing could ask for its episodes.
fn season(season: wire::Season) -> Option<Season> {
    let number = season.season_number?;
    let title = season_name(number);
    Some(Season {
        number,
        episode_count: season.episode_count.unwrap_or(0),
        played: is_played(season.user_data.as_ref()),
        is_specials: season.is_specials == Some(true) || number == 0,
        tab: tab(title.clone(), &season),
        title,
        content_id: season.content_id.unwrap_or_default(),
    })
}

fn tab(name: String, season: &wire::Season) -> Tab {
    let counts = season.user_data.as_ref();
    let total = season.episode_count.unwrap_or(0).max(0);
    let watched = counts.and_then(|counts| counts.watched_count);
    let watched = watched.unwrap_or(0).max(0);
    let left = counts.and_then(|counts| counts.unplayed_count);
    let left = left.unwrap_or(total - watched).max(0);
    let episodes = |count| match count {
        1 => "1 episode".to_owned(),
        count => format!("{count} episodes"),
    };
    if is_played(counts) || watched == 0 || left == 0 {
        return Tab {
            name,
            count: episodes(total),
            watched: 0.0,
            accessible_count: episodes(total),
        };
    }
    Tab {
        name,
        count: format!("{left} left"),
        watched: if watched < total {
            watched as f64 / total as f64
        } else {
            0.0
        },
        accessible_count: format!("{} left", episodes(left)),
    }
}

fn is_played(watched: Option<&wire::WatchRollup>) -> bool {
    watched.and_then(|watched| watched.played) == Some(true)
}

#[derive(Deserialize)]
pub struct EpisodesArguments {
    series_id: String,
    season: i64,
}

/// Serializes as C# reads it (`EpisodeCard`).
#[derive(Serialize)]
pub struct Episode {
    content_id: String,
    season_number: i64,
    episode_number: i64,
    /// The last episode its file plays.
    #[serde(skip_serializing_if = "Option::is_none")]
    episode_number_end: Option<i64>,
    /// The later episodes in its file, which have no rows of their own.
    spanned_episodes: Vec<SpannedEpisode>,
    title: String,
    overview: Option<String>,
    still_url: Option<Address>,
    air_date: Option<Date>,
    runtime_minutes: Option<i64>,
    /// The watched share.
    progress: Option<f64>,
    played: bool,
    is_in_progress: bool,
    /// Where Play resumes.
    resume_seconds: Option<f64>,
    position_seconds: Option<f64>,
    duration_seconds: Option<f64>,
}

#[derive(Serialize)]
struct SpannedEpisode {
    content_id: String,
    episode_number: i64,
    title: String,
    overview: Option<String>,
}

/// In the server's order.
pub fn episodes(api: Api, arguments: &EpisodesArguments) -> Result<Vec<Episode>, ApiError> {
    let (series, season) = (encoded(&arguments.series_id), arguments.season);
    let path = format!("/api/v2/catalog/series/{series}/seasons/{season}/episodes");
    let body = api.get_bytes(&path, &[("still_width", STILL_WIDTH)])?;
    let answer: wire::Episodes = read_answer(&body)?;
    let resolver = Resolver::new(api.server);
    let episodes = answer.items.into_iter().flatten();
    Ok(episodes
        .map(|item| episode(item, season, &resolver))
        .collect())
}

fn episode(item: wire::Episode, season_number: i64, resolver: &Resolver) -> Episode {
    let number = item.episode_number.unwrap_or(0);
    let watched = item.user_data.unwrap_or_default();
    let above_zero = |seconds: Option<f64>| seconds.filter(|&seconds| seconds > 0.0);
    let position = above_zero(watched.position_seconds);
    let progress = position
        .zip(above_zero(watched.duration_seconds))
        .map(|(position, duration)| (position / duration).min(1.0));
    let spanned = item.spanned_episodes.into_iter().flatten();
    Episode {
        content_id: item.content_id.unwrap_or_default(),
        season_number,
        episode_number: number,
        episode_number_end: item.episode_number_end.filter(|&end| end > number),
        spanned_episodes: spanned.filter_map(spanned_episode).collect(),
        title: item.title.unwrap_or_default(),
        overview: item.overview,
        still_url: resolver.resolve(item.still_url.as_deref()),
        air_date: item.air_date,
        runtime_minutes: item.runtime.filter(|&minutes| minutes > 0),
        progress,
        played: watched.played == Some(true),
        is_in_progress: watched.is_in_progress == Some(true),
        resume_seconds: resume_position(watched.position_seconds, watched.duration_seconds),
        position_seconds: watched.position_seconds,
        duration_seconds: watched.duration_seconds,
    }
}

fn spanned_episode(item: wire::SpannedEpisode) -> Option<SpannedEpisode> {
    Some(SpannedEpisode {
        content_id: item.content_id.filter(|id| !is_blank(Some(id)))?,
        episode_number: item.episode_number.unwrap_or(0),
        title: item.title.unwrap_or_default(),
        overview: item.overview,
    })
}
