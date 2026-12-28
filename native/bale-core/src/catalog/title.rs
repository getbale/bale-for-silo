//! A title as its page, the player and Home's hero show it (`ItemDetail`), from the server's detail of it. Its texts are
//! finished; its files are read when something chooses or plays one of them.
//!
//! Wording and order follow Silo's Android TV app (TvDetailMetadata, TvDetailHero, TvItemDetailScreen).

pub mod credits;
mod files;
mod kind;
mod listing;
mod questions;
pub mod trailers;

pub use questions::{StartFile, StartRefusal};

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::address::{Address, Resolver};
use super::metadata::{facts, raw_ratings, source_tokens};
use super::ratings::DisplayRating;
use super::wire::{
    self, CatalogItemDetail, CatalogItemOverlay, CatalogItemUserState, CatalogRating,
};
use crate::dotnet::{contains_ignore_case, is_blank, non_empty};
use crate::models::{FileVersion, PlaybackVariant, SubtitleTrackSignature};

use credits::{CastMember, DetailFact};
use files::Files;
use trailers::Trailer;

/// Serializes as C# reads it (`ItemDetail`), without what only the choice of a file and its tracks and the art of its
/// episodes go by. A clone shares the files.
#[derive(Clone, Debug, Serialize)]
pub struct Title {
    pub content_id: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// On an episode its series'.
    pub title: String,
    /// An episode's own title.
    pub subtitle: Option<String>,
    pub logo_url: Option<Address>,
    pub backdrop_url: Option<Address>,
    pub tagline: Option<String>,
    pub overview: Option<String>,
    /// "Movie", "Documentary"; "Season 1", "Episode 2", "Drama".
    pub source_tokens: Vec<String>,
    pub content_rating: Option<String>,
    /// "1997", "29 Seasons"; "2026", "1h 19m".
    pub facts: Vec<String>,
    /// "4K", "DOLBY VISION", "5.1".
    pub quality_badges: Vec<&'static str>,
    /// "Starring A, B, C" on a series, "Directed by X" on everything else.
    pub credit_line: Option<String>,
    pub cast: Vec<CastMember>,
    pub series_id: Option<String>,
    /// What Play starts: a series' next episode, everything else itself.
    pub play_target_id: String,
    pub play_season_number: Option<i64>,
    /// Where Play resumes.
    pub resume_seconds: Option<f64>,
    pub flags: Flags,
    pub ratings: Vec<DisplayRating>,
    /// An episode's air date and length.
    pub compact_episode_facts: Option<Vec<String>>,
    pub genres: Vec<String>,
    #[serde(skip)]
    pub series_poster_url: Option<Address>,
    #[serde(skip)]
    pub episode_rail_backdrop_url: Option<Address>,
    pub series_title: Option<String>,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub year: Option<i64>,
    #[serde(skip)]
    pub last_file_id: Option<String>,
    /// "" names the unnamed edition.
    #[serde(skip)]
    pub last_edition_key: Option<String>,
    /// The saved position as it is, where `resume_seconds` leaves out the start and the end.
    pub playback_position_seconds: Option<f64>,
    pub duration_seconds: Option<f64>,
    #[serde(skip)]
    pub effective_subtitle_language: Option<String>,
    #[serde(skip)]
    pub effective_subtitle_mode: Option<String>,
    #[serde(skip)]
    pub effective_show_forced_subtitles: Option<bool>,
    #[serde(skip)]
    pub effective_subtitle_track_signature: Option<SubtitleTrackSignature>,
    pub trailers: Vec<Trailer>,
    pub details: Vec<DetailFact>,
    #[serde(skip)]
    files: Arc<Files>,
}

/// The viewer's own flags.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Flags {
    pub in_watchlist: bool,
    pub is_favorite: bool,
    pub played: bool,
}

/// One of them, as events and writes name it.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    Watchlist,
    Favorite,
    /// Of a season or a series: all its episodes.
    Watched,
}

impl Title {
    pub fn read(answer: &[u8], server: &str) -> Result<Self, String> {
        let item = wire::read(answer)?;
        let files = Arc::new(Files::of(answer));
        Ok(Self::new(&item, files, &Resolver::new(server)))
    }

    fn new(item: &CatalogItemDetail, files: Arc<Files>, resolver: &Resolver) -> Self {
        let kind = item.kind.as_deref();
        let is_episode = kind == Some("episode");
        let is_series = kind == Some("series");
        let of_series = |series: &Option<String>, own: &Option<String>| {
            resolver.resolve(if is_series { own } else { series }.as_deref())
        };
        let series_title = item.series_title.as_ref();
        let series_backdrop = item.series_backdrop_url.as_ref().filter(|_| is_episode);
        let genres = item.genres.as_deref().unwrap_or_default();
        let cast = item.cast.as_deref().unwrap_or_default();
        let crew = item.crew.as_deref().unwrap_or_default();
        let watched = item.user_data.as_ref();
        // What a series or a season has is its episodes' and says nothing about where to start.
        let position = watched
            .and_then(|watched| watched.position_seconds)
            .filter(|_| !is_series && kind != Some("season"));
        let watched_duration = watched.and_then(|watched| watched.duration_seconds);
        Self {
            content_id: item.content_id.clone().unwrap_or_default(),
            kind: item.kind.clone().unwrap_or_default(),
            title: series_title
                .filter(|title| is_episode && !title.is_empty())
                .or(item.title.as_ref())
                .cloned()
                .unwrap_or_default(),
            subtitle: item.title.clone().filter(|_| is_episode),
            logo_url: resolver.resolve(item.logo_url.as_deref()),
            backdrop_url: resolver.resolve(
                series_backdrop
                    .or(item.backdrop_url.as_ref())
                    .map(String::as_str),
            ),
            tagline: item
                .tagline
                .clone()
                .filter(|tagline| !is_blank(Some(tagline))),
            overview: item.overview.clone(),
            source_tokens: if is_episode {
                episode_tokens(item.season_number, item.episode_number, genres)
            } else {
                source_tokens(kind, genres)
            },
            content_rating: non_empty(item.content_rating.as_deref()).map(str::to_owned),
            facts: facts(kind, None, item.year, item.runtime, item.season_count),
            quality_badges: item
                .overlay_summary
                .as_ref()
                .map(quality_badges)
                .unwrap_or_default(),
            credit_line: if is_series {
                credits::starring(cast)
            } else {
                credits::directed_by(crew)
            },
            cast: credits::cast(cast, resolver),
            series_id: if is_series {
                item.content_id.clone()
            } else {
                item.series_id.clone()
            },
            play_target_id: item
                .play_content_id
                .as_ref()
                .or(item.content_id.as_ref())
                .cloned()
                .unwrap_or_default(),
            play_season_number: item.play_season_number,
            resume_seconds: resume_position(position, watched_duration),
            flags: Flags::new(item.user_state.as_ref()),
            ratings: match &item.ratings {
                Some(ratings) => ratings.iter().filter_map(rating).collect(),
                None => raw_ratings(item.rating_imdb, item.rating_tmdb),
            },
            compact_episode_facts: is_episode.then(|| {
                let aired = item.air_date.or(item.release_date);
                facts(kind, aired, item.year, item.runtime, None)
            }),
            genres: known(genres).map(str::to_owned).collect(),
            series_poster_url: of_series(&item.series_poster_url, &item.poster_url),
            episode_rail_backdrop_url: of_series(&item.series_backdrop_url, &item.backdrop_url),
            series_title: non_empty(series_title.map(String::as_str)).map(str::to_owned),
            season_number: item.season_number,
            episode_number: item.episode_number,
            year: item.year,
            last_file_id: watched.and_then(|watched| watched.last_file_id.clone()),
            last_edition_key: watched.and_then(|watched| watched.last_edition_key.clone()),
            playback_position_seconds: position,
            duration_seconds: item.duration_seconds.or(watched_duration),
            effective_subtitle_language: item.effective_subtitle_language.clone(),
            effective_subtitle_mode: item.effective_subtitle_mode.clone(),
            effective_show_forced_subtitles: item.effective_show_forced_subtitles,
            effective_subtitle_track_signature: item.effective_subtitle_track_signature.clone(),
            trailers: trailers::trailers(item, resolver),
            details: credits::details(item),
            files,
        }
    }

    /// Takes the watched state of a later read: what Play starts and where, and the flags but
    /// for `kept`, which may be newer than that read. Text, files and tracks stay.
    pub fn take_watched(&mut self, read: &Self, kept: &[Flag]) {
        let shown = std::mem::replace(&mut self.flags, read.flags);
        for &flag in kept {
            self.flags.set(flag, shown.get(flag));
        }
        self.play_target_id.clone_from(&read.play_target_id);
        self.play_season_number = read.play_season_number;
        self.resume_seconds = read.resume_seconds;
        self.playback_position_seconds = read.playback_position_seconds;
        self.last_file_id.clone_from(&read.last_file_id);
        self.last_edition_key.clone_from(&read.last_edition_key);
    }

    /// Takes the files and the server's choice of tracks from a later read.
    pub fn take_tracks(&mut self, read: &Self) {
        self.files = Arc::clone(&read.files);
        self.last_file_id.clone_from(&read.last_file_id);
        self.last_edition_key.clone_from(&read.last_edition_key);
        self.effective_subtitle_language
            .clone_from(&read.effective_subtitle_language);
        self.effective_subtitle_mode
            .clone_from(&read.effective_subtitle_mode);
        self.effective_show_forced_subtitles = read.effective_show_forced_subtitles;
        self.effective_subtitle_track_signature
            .clone_from(&read.effective_subtitle_track_signature);
    }

    /// The files it plays, in the server's order.
    pub fn versions(&self) -> &[FileVersion] {
        self.files.versions()
    }

    /// The server's own groups of them: editions and the parts of each.
    pub fn variants(&self) -> &[PlaybackVariant] {
        self.files.variants()
    }

    pub fn version(&self, file_id: Option<&str>) -> Option<&FileVersion> {
        let mut versions = self.versions().iter();
        versions.find(|version| version.file_id.as_deref() == file_id)
    }
}

impl Flags {
    fn new(state: Option<&CatalogItemUserState>) -> Self {
        let flag = |flag: fn(&CatalogItemUserState) -> Option<bool>| {
            state.and_then(flag).unwrap_or_default()
        };
        Self {
            in_watchlist: flag(|state| state.in_watchlist),
            is_favorite: flag(|state| state.is_favorite),
            played: flag(|state| state.played),
        }
    }

    pub fn get(self, flag: Flag) -> bool {
        match flag {
            Flag::Watchlist => self.in_watchlist,
            Flag::Favorite => self.is_favorite,
            Flag::Watched => self.played,
        }
    }

    pub fn set(&mut self, flag: Flag, on: bool) {
        *match flag {
            Flag::Watchlist => &mut self.in_watchlist,
            Flag::Favorite => &mut self.is_favorite,
            Flag::Watched => &mut self.played,
        } = on;
    }
}

/// The values that aren't blank, as they came.
fn known(values: &[String]) -> impl Iterator<Item = &str> {
    let values = values.iter().map(String::as_str);
    values.filter(|value| !is_blank(Some(value)))
}

/// "Season 1", "Episode 2", "Drama": an episode's first genre only.
fn episode_tokens(season: Option<i64>, episode: Option<i64>, genres: &[String]) -> Vec<String> {
    let season = season.map(season_name);
    let episode = episode.filter(|&number| number > 0);
    let episode = episode.map(|number| format!("Episode {number}"));
    let genre = known(genres).next().map(str::to_owned);
    season.into_iter().chain(episode).chain(genre).collect()
}

/// "Specials" for season zero.
pub fn season_name(number: i64) -> String {
    match number {
        0 => "Specials".to_owned(),
        number => format!("Season {number}"),
    }
}

/// "4K", "DOLBY VISION", "5.1", from what the server sums up of the title's files.
fn quality_badges(overlay: &CatalogItemOverlay) -> Vec<&'static str> {
    let resolution = match overlay.resolution.as_deref() {
        Some("2160p") => Some("4K"),
        Some("1080p" | "720p") => Some("HD"),
        _ => None,
    };
    let hdr = match overlay.hdr.as_deref().unwrap_or_default() {
        "" => None,
        hdr if contains_ignore_case(Some(hdr), "DV") => Some("DOLBY VISION"),
        _ => Some("HDR"),
    };
    let channels = match overlay.audio_channels.as_deref() {
        Some("5.1") => Some("5.1"),
        Some("7.1") => Some("7.1"),
        _ => None,
    };
    [resolution, hdr, channels].into_iter().flatten().collect()
}

/// One of the server's own ratings, as it formats it.
fn rating(rating: &CatalogRating) -> Option<DisplayRating> {
    let shown = |text: &Option<String>| text.clone().filter(|text| !is_blank(Some(text)));
    Some(DisplayRating {
        source: rating.source.clone().unwrap_or_default().into(),
        name: shown(&rating.name)?.into(),
        display: shown(&rating.display)?,
    })
}

/// Where Play resumes: nowhere in the first 30 seconds and the last five (TvItemDetailScreen.resumePositionSeconds).
pub fn resume_position(position: Option<f64>, duration: Option<f64>) -> Option<f64> {
    let duration = duration.filter(|&duration| duration > 0.0)?;
    position.filter(|&position| position > 30.0 && position < duration - 5.0)
}

#[cfg(test)]
mod tests;
