//! What the page reads and writes, as calls to the server. `library` is the one the page was opened from.

use super::events::{Answer, Read, Write};
use crate::api::{Api, ApiError};
use crate::artwork_settings;
use crate::catalog::title::Flag;
use crate::formatting::options::SelectorKind;
use crate::session_memory::Memory;
use crate::title_calls::{
    self, CollectionsArguments, EpisodesArguments, FlagArguments, SeasonsArguments,
    SimilarArguments, StateArguments, TitleArguments, TrackChoiceArguments, TrackKind,
};
use crate::title_choice::TrackWrite;

impl Read {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Title { .. } => "a title",
            Self::Episode { .. } => "an episode's title",
            Self::Tracks { .. } => "a title's tracks",
            Self::Seasons { .. } => "a title's seasons",
            Self::Episodes { .. } => "a season's episodes",
            Self::Similar { .. } => "similar titles",
            Self::Collections { .. } => "a title's collections",
            Self::Art => "the settings of a title's art",
            Self::State { .. } => "a title's state",
        }
    }

    pub fn make(
        &self,
        api: Api,
        memory: &Memory,
        library: Option<&str>,
    ) -> Result<Answer, ApiError> {
        let titles = &memory.titles;
        let library_id = || library.map(str::to_owned);
        match self {
            Self::Title { id } | Self::Episode { id } => {
                titles.title(api, &title(id, library)).map(Answer::Title)
            }
            // The choice of a track is in no answer from before it.
            Self::Tracks { id } => titles
                .title_now(api, &title(id, library))
                .map(Answer::Title),
            Self::Seasons { id } => {
                let arguments = SeasonsArguments {
                    series_id: id.clone(),
                    library_id: library_id(),
                    native: true,
                };
                title_calls::seasons(api, &arguments).map(Answer::Seasons)
            }
            Self::Episodes {
                id,
                season,
                season_id,
            } => {
                let arguments = EpisodesArguments {
                    series_id: id.clone(),
                    season: *season,
                    season_id: Some(season_id.clone()),
                    library_id: library_id(),
                    native: true,
                };
                title_calls::season_episodes(api, &arguments).map(Answer::Episodes)
            }
            Self::Similar { id } => {
                let arguments = SimilarArguments { id: id.clone() };
                title_calls::similar(api, &arguments).map(Answer::Similar)
            }
            Self::Collections { id, kind } => {
                let arguments = CollectionsArguments {
                    id: id.clone(),
                    kind: kind.clone(),
                };
                title_calls::collections(api, &arguments).map(Answer::Collections)
            }
            Self::Art => artwork_settings::read(api, &memory.settings_contract).map(Answer::Art),
            Self::State {
                id,
                series,
                playing,
                seasons,
            } => {
                let arguments = StateArguments::for_page(
                    id.clone(),
                    series.clone(),
                    playing.clone(),
                    seasons.clone(),
                    library_id(),
                );
                let state = titles.title_state(api, &arguments)?;
                Ok(Answer::State(Box::new(state)))
            }
        }
    }

    /// The answer when the session has it already: that of a title which was read ahead, or a moment ago.
    pub fn at_hand(&self, api: Api, memory: &Memory, library: Option<&str>) -> Option<Answer> {
        match self {
            Self::Title { id } | Self::Episode { id } => {
                let kept = memory.titles.title_at_hand(api, &title(id, library));
                kept.map(Answer::Title)
            }
            _ => None,
        }
    }
}

fn title(id: &str, library: Option<&str>) -> TitleArguments {
    TitleArguments::for_page(id.to_owned(), library.map(str::to_owned))
}

impl Write {
    pub fn name(&self) -> &'static str {
        match self.flag {
            Flag::Watchlist => "a title's watchlist",
            Flag::Favorite => "a title's favorite",
            Flag::Watched => "a title's watched",
        }
    }

    pub fn make(&self, api: Api) -> Result<(), ApiError> {
        let arguments = FlagArguments {
            id: self.id.clone(),
            flag: self.flag,
            on: self.on,
        };
        title_calls::set_flag(api, &arguments)
    }
}

impl TrackWrite {
    pub fn make(&self, api: Api) -> Result<(), ApiError> {
        let body = self.body.as_ref().map(serde_json::to_value).transpose();
        let arguments = TrackChoiceArguments {
            owner_id: self.owner_id.clone(),
            kind: match self.kind {
                SelectorKind::Subtitles => TrackKind::Subtitles,
                _ => TrackKind::Audio,
            },
            body: body.map_err(|_| ApiError::Invalid("A track choice is no JSON."))?,
        };
        title_calls::choose_track(api, &arguments)
    }
}
