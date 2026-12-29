//! A series' seasons and their episodes as its page and the player know them, and the
//! rules of a season: which one opens, which of its episodes is suggested, what an episode is called and shows.

use std::sync::Arc;

use serde::Serialize;

use super::address::{Address, Resolver};
use super::artwork::WideArtRules;
use super::metadata::{join, runtime, short_date};
use super::title::{Title, resume_position, season_name};
use super::wire::{self, Date};
use crate::artwork_settings::EpisodeImages;
use crate::dotnet::{is_blank, ordinal_cmp};
use crate::region_formats::Grouping;

/// Serializes without the tab, which only the page's drawing shows.
#[derive(Clone, Debug, Serialize)]
pub struct Season {
    pub number: i64,
    pub title: String,
    pub episode_count: i64,
    pub content_id: String,
    pub played: bool,
    pub is_specials: bool,
    #[serde(skip)]
    pub tab: Tab,
}

/// The season's tab over its episodes.
#[derive(Clone, Debug)]
pub struct Tab {
    pub name: String,
    pub count: EpisodeCount,
    /// The watched share of a started season.
    pub watched: f64,
}

/// The number of episodes on a season's tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EpisodeCount {
    All(u64),
    /// Of a started season.
    Left(u64),
}

impl EpisodeCount {
    /// "4 left", "13 episodes".
    pub fn text(self, thousands: &Grouping) -> String {
        match self {
            Self::All(count) => episode_count(count, thousands),
            Self::Left(count) => format!("{} left", thousands.count(count)),
        }
    }

    /// As Narrator says it: "4 episodes left".
    pub fn spoken(self, thousands: &Grouping) -> String {
        match self {
            Self::All(count) => episode_count(count, thousands),
            Self::Left(count) => format!("{} left", episode_count(count, thousands)),
        }
    }
}

fn episode_count(count: u64, thousands: &Grouping) -> String {
    thousands.counted(count, "episode", "episodes")
}

/// Specials first, then by number, as the server, the web and the other Silo clients list them (CatalogModels.kt
/// sortedForDisplay).
pub fn seasons(answer: wire::Seasons) -> Vec<Season> {
    let seasons = answer.items.into_iter().flatten();
    let mut seasons: Vec<Season> = seasons.filter_map(season).collect();
    seasons.sort_by(|a, b| {
        (b.is_specials.cmp(&a.is_specials))
            .then(a.number.cmp(&b.number))
            .then_with(|| ordinal_cmp(Some(&a.content_id), Some(&b.content_id)))
    });
    seasons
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
    if is_played(counts) || watched == 0 || left == 0 {
        return Tab {
            name,
            count: EpisodeCount::All(total.unsigned_abs()),
            watched: 0.0,
        };
    }
    Tab {
        name,
        count: EpisodeCount::Left(left.unsigned_abs()),
        watched: if watched < total {
            watched as f64 / total as f64
        } else {
            0.0
        },
    }
}

fn is_played(watched: Option<&wire::WatchRollup>) -> bool {
    watched.and_then(|watched| watched.played) == Some(true)
}

/// The season a series opens on by itself: its play target's, else the first; Specials only when it has nothing else
/// (PM-Series-2). None without seasons.
pub fn opening_season<'a>(
    seasons: impl Iterator<Item = &'a Season> + Clone,
    play_season: Option<i64>,
) -> Option<usize> {
    let numbered = |wanted: &dyn Fn(&Season) -> bool| {
        let mut seasons = seasons.clone();
        seasons.position(|season| !season.is_specials && wanted(season))
    };
    numbered(&|season| Some(season.number) == play_season)
        .or_else(|| numbered(&|_| true))
        .or_else(|| seasons.clone().next().map(|_| 0))
}

/// Serializes without what only the choice of an episode and its art goes by.
#[derive(Clone, Debug, Serialize)]
pub struct Episode {
    pub content_id: String,
    pub season_number: i64,
    pub episode_number: i64,
    /// The last episode its file plays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_number_end: Option<i64>,
    /// The later episodes in its file, which have no rows of their own.
    pub spanned_episodes: Vec<SpannedEpisode>,
    pub title: String,
    pub overview: Option<String>,
    pub still_url: Option<Address>,
    pub air_date: Option<Date>,
    pub runtime_minutes: Option<i64>,
    /// The watched share.
    pub progress: Option<f64>,
    pub played: bool,
    #[serde(skip)]
    pub is_in_progress: bool,
    /// Where Play resumes.
    pub resume_seconds: Option<f64>,
    #[serde(skip)]
    pub position_seconds: Option<f64>,
    pub duration_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SpannedEpisode {
    pub content_id: String,
    pub episode_number: i64,
    pub title: String,
    pub overview: Option<String>,
}

/// In the server's order.
pub fn episodes(answer: wire::Episodes, season: i64, resolver: &Resolver) -> Vec<Episode> {
    let episodes = answer.items.into_iter().flatten();
    episodes
        .map(|item| episode(item, season, resolver))
        .collect()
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

/// What an episode's card draws of its own or its series' art (ui-components.md "Wide card art").
#[derive(Debug, PartialEq)]
pub enum RailArt<'a> {
    Picture(&'a Address),
    /// The series' logo over a blurred background; without a logo the background alone.
    TitleArt {
        logo: Option<&'a Address>,
        background: Option<&'a Address>,
    },
    None,
}

impl Episode {
    /// Whether this row plays `id`: its own episode, or a later one in its file.
    pub fn plays(&self, id: &str) -> bool {
        let mut spanned = self.spanned_episodes.iter();
        !id.is_empty() && (self.content_id == id || spanned.any(|episode| episode.content_id == id))
    }

    /// The last episode this row plays.
    pub fn last_number(&self) -> i64 {
        let end = self.episode_number_end.unwrap_or(self.episode_number);
        end.max(self.episode_number)
    }

    /// The caption in the rail: "3  Pilot", "3–4  Pilot"; its code for one without a number.
    pub fn rail_caption(&self) -> String {
        let (number, title) = (self.episode_number, &self.title);
        if number > 0 {
            let last = self.last_number();
            return if last > number {
                format!("{number}–{last}  {title}")
            } else {
                format!("{number}  {title}")
            };
        }
        let code = episode_code(Some(self.season_number), number, self.episode_number_end);
        if is_blank(Some(title)) {
            code
        } else {
            format!("{code} · {}", title.trim())
        }
    }

    /// The hero names the episode first: "Pilot · While the boys…".
    #[cfg(test)]
    pub fn synopsis(&self) -> String {
        synopsis(Some(&self.title), self.overview.as_deref())
    }

    /// "Aug 13, 1997", "22 min".
    pub fn facts(&self) -> Vec<String> {
        let aired = self.air_date.map(short_date);
        let length = runtime(self.runtime_minutes);
        aired.into_iter().chain(length).collect()
    }

    /// Marked watched or unwatched: either clears where it would resume.
    pub fn with_played(&self, played: bool) -> Self {
        Self {
            played,
            progress: None,
            resume_seconds: None,
            is_in_progress: false,
            position_seconds: None,
            ..self.clone()
        }
    }

    /// The still, unless it could spoil an episode the viewer hasn't started; else the series' logo over its art. With
    /// title art off, that art alone.
    pub fn rail_art<'a>(&'a self, series: &'a Title, rules: &WideArtRules) -> RailArt<'a> {
        let hidden = rules.episode_images == EpisodeImages::HideUnwatched && !self.is_started();
        if let Some(still) = self.still_url.as_ref().filter(|_| !hidden) {
            return RailArt::Picture(still);
        }
        let wide = series.episode_rail_backdrop_url.as_ref();
        let logo = series.logo_url.as_ref();
        match (rules.show_title_art, logo, wide) {
            (true, Some(_), _) => RailArt::TitleArt {
                logo,
                background: wide.or(series.series_poster_url.as_ref()),
            },
            (true, None, Some(wide)) => RailArt::Picture(wide),
            (false, _, Some(_)) => RailArt::TitleArt {
                logo: None,
                background: wide,
            },
            (_, _, None) => RailArt::None,
        }
    }

    /// Android EpisodeSpoilers.isUnwatched: any position counts as started.
    fn is_started(&self) -> bool {
        let position = self.position_seconds.or(self.progress);
        self.played || self.is_in_progress || position.is_some_and(|position| position > 0.0)
    }
}

/// "Pilot · While the boys…", of the parts there are. A server's name can end in blanks, which would show before the dot.
pub fn synopsis(title: Option<&str>, overview: Option<&str>) -> String {
    join(title.into_iter().chain(overview).map(str::trim))
}

/// "S01E02", "S12E15–E16" for a file with several; without the season "E02".
pub fn episode_code(season: Option<i64>, episode: i64, end: Option<i64>) -> String {
    let two_digits = |number: i64| {
        let sign = if number < 0 { "-" } else { "" };
        format!("{sign}{:02}", number.unsigned_abs())
    };
    let season = season.map(|season| format!("S{}", two_digits(season)));
    let mut code = format!("{}E{}", season.unwrap_or_default(), two_digits(episode));
    if let Some(end) = end.filter(|&end| end > episode) {
        code.push_str(&format!("–E{}", two_digits(end)));
    }
    code
}

/// The row that plays `id`: its own, else the one whose file holds it (Apple 45978a13).
pub fn playing(episodes: &[Arc<Episode>], id: &str) -> Option<usize> {
    let mut rows = episodes.iter();
    let own = rows.position(|episode| !id.is_empty() && episode.content_id == id);
    own.or_else(|| episodes.iter().position(|episode| episode.plays(id)))
}

/// The episode a season suggests (TvItemDetailViewModel.resolveNextUpEpisode): the started one, else the first not yet
/// watched, else the first.
pub fn suggested(episodes: &[Arc<Episode>]) -> Option<usize> {
    let position = |wanted: fn(&Episode) -> bool| episodes.iter().position(|row| wanted(row));
    position(|episode| episode.is_in_progress)
        .or_else(|| position(|episode| !episode.played))
        .or((!episodes.is_empty()).then_some(0))
}

#[cfg(test)]
mod tests;
