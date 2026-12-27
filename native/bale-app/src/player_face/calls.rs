//! What the face asks the server, with the calls that the pages use.

use std::sync::Arc;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::address::Address;
use bale_core::catalog::episodes::{Episode, playing};
use bale_core::catalog::title::Title;
use bale_core::playback_calls::markers::{self, FileArguments};
use bale_core::playback_up_next::{SeasonChoiceInfo, first_in_season, next_in_season, next_season};
use bale_core::session_memory::Memory;
use bale_core::skip_markers::MarkerTimeline;
use bale_core::title_calls::{
    EpisodesArguments, SeasonsArguments, TitleArguments, episodes, seasons,
};
use bale_core::title_choice::AutoSettings;
use bale_core::viewer_settings::{Change, NextEpisodeMode};

use crate::page;

#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// The logo of an episode's series, for the start screen of this number.
    SeriesLogo {
        start: u32,
        series: String,
        library: Option<String>,
    },
    /// Of the file that plays.
    Markers {
        attempt: u64,
        file: String,
    },
    NextEpisode(NextEpisode),
    ReadSettings {
        attempt: u64,
        viewer: u64,
    },
    SaveMode {
        attempt: u64,
        viewer: u64,
        mode: NextEpisodeMode,
    },
    /// The title of the next episode, once the choices of tracks are saved.
    NextTitle {
        id: String,
        library: Option<String>,
    },
    /// The settings that decide its tracks. `audio_language`: what is known of that one already.
    Auto {
        audio_language: Option<String>,
    },
}

/// The episode that plays, by which the next one is found.
#[derive(Clone, Debug, PartialEq)]
pub struct NextEpisode {
    pub attempt: u64,
    pub series: String,
    pub season: i64,
    pub episode: i64,
    pub id: String,
    pub library: Option<String>,
}

#[derive(Debug)]
pub enum Answer {
    Logo(Option<Address>),
    /// None: the server says nothing of them.
    Markers(Option<MarkerTimeline>),
    NextEpisode(Option<Episode>),
    /// The settings have it.
    Settings,
    NextTitle(Arc<Title>),
    Auto(AutoSettings),
}

impl NextEpisode {
    /// The one after it in its season, else the first of the next season that has any.
    fn find(&self, api: Api) -> Result<Option<Episode>, ApiError> {
        let mut rows: Vec<Arc<Episode>> = self.episodes(api, self.season)?;
        // A file can hold more than one episode: the next is the one after its last.
        let row = playing(&rows, &self.id);
        let last = row.map_or(self.episode, |row| rows[row].last_number());
        let mut next = next_in_season(&numbers(&rows), last);
        if next.is_none() {
            let arguments = SeasonsArguments {
                series_id: self.series.clone(),
                library_id: self.library.clone(),
            };
            let all = seasons(api, &arguments)?;
            let all = all.iter().map(|season| SeasonChoiceInfo {
                number: season.number,
                episode_count: season.episode_count,
                is_specials: season.is_specials.into(),
                _pad: [0; 7],
            });
            let Some(following) = next_season(&all.collect::<Vec<_>>(), self.season) else {
                return Ok(None);
            };
            rows = self.episodes(api, following)?;
            next = first_in_season(&numbers(&rows));
        }
        Ok(next.map(|next| Arc::unwrap_or_clone(rows.swap_remove(next))))
    }

    fn episodes(&self, api: Api, season: i64) -> Result<Vec<Arc<Episode>>, ApiError> {
        let arguments = EpisodesArguments {
            series_id: self.series.clone(),
            season,
            season_id: None,
            library_id: self.library.clone(),
        };
        let rows = episodes(api, &arguments)?;
        Ok(rows.into_iter().map(Arc::new).collect())
    }
}

fn numbers(episodes: &[Arc<Episode>]) -> Vec<i64> {
    let episodes = episodes.iter();
    episodes.map(|episode| episode.episode_number).collect()
}

impl Call {
    fn title(&self) -> Option<TitleArguments> {
        match self {
            Self::SeriesLogo {
                series: id,
                library,
                ..
            }
            | Self::NextTitle { id, library } => {
                Some(TitleArguments::for_page(id.clone(), library.clone()))
            }
            _ => None,
        }
    }

    fn of_title(&self, title: Arc<Title>) -> Answer {
        match self {
            Self::SeriesLogo { .. } => Answer::Logo(title.logo_url.clone()),
            _ => Answer::NextTitle(title),
        }
    }
}

impl page::Call for Call {
    type Answer = Answer;

    /// As the log has always called what went wrong.
    fn name(&self) -> &'static str {
        match self {
            Self::SeriesLogo { .. } => "start logo",
            Self::Markers { .. } => "markers read",
            Self::NextEpisode(_) => "up next",
            Self::ReadSettings { .. } => "next episode read",
            Self::SaveMode { .. } => "next episode write",
            Self::NextTitle { .. } => "up next advance",
            Self::Auto { .. } => "up next track policy",
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        if let Some(title) = self.title() {
            let title = memory.titles.title(api, &title)?;
            return Ok(self.of_title(title));
        }
        match self {
            Self::Markers { file, .. } => {
                let file = FileArguments { file: file.clone() };
                markers::of_file(api, &file).map(Answer::Markers)
            }
            Self::NextEpisode(next) => next.find(api).map(Answer::NextEpisode),
            Self::ReadSettings { viewer, .. } => {
                let read = memory.settings.read_playback(api, *viewer);
                read.map(|()| Answer::Settings)
            }
            Self::SaveMode { viewer, mode, .. } => {
                let change = Change::NextEpisode(Some(*mode));
                let changed = memory.settings.change(api, *viewer, &change);
                changed.map(|()| Answer::Settings)
            }
            _ => {
                let Self::Auto { audio_language } = self else {
                    return Err(ApiError::Stopped);
                };
                AutoSettings::read(api, audio_language.as_deref()).map(Answer::Auto)
            }
        }
    }

    fn may_be_at_hand(&self) -> bool {
        matches!(self, Self::SeriesLogo { .. })
    }

    fn at_hand(&self, api: Api, memory: &Memory) -> Option<Answer> {
        let title = memory.titles.title_at_hand(api, &self.title()?)?;
        Some(self.of_title(title))
    }

    fn prepare(&self, memory: &Memory) {
        // The server starts the next episode with the choices that were made during this one, once it has them.
        if matches!(self, Self::NextTitle { .. }) {
            memory.titles.settle_tracks();
        }
    }

    fn outlives_the_visit(&self) -> bool {
        matches!(self, Self::ReadSettings { .. } | Self::SaveMode { .. })
    }
}
