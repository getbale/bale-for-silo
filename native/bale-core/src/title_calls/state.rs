//! What a title's page takes after something on it was marked watched, read side by side. One read that fails fails them
//! all: the page never mixes two states.

use std::sync::Arc;

use serde::Deserialize;

use super::{
    EpisodesArguments, SeasonsArguments, TitleArguments, episodes, page_backdrop_width, seasons,
    title,
};
use crate::api::{Api, ApiError};
use crate::catalog::TitleState;
use crate::catalog::episodes::{Episode, Season};
use crate::catalog::title::Title;
use crate::page_calls::{at_once, ends_call};

#[derive(Deserialize)]
pub struct StateArguments {
    id: String,
    /// The series whose seasons and episodes the page shows; null when it shows none.
    series: Option<String>,
    /// The episode Play plays, when that isn't the title itself.
    playing: Option<String>,
    /// The numbers of the seasons whose episodes the page holds.
    seasons: Vec<i64>,
    /// The library the page was opened from.
    #[serde(default)]
    pub(super) library_id: Option<String>,
    backdrop_width: i32,
}

impl StateArguments {
    /// As [`TitleArguments::for_page`].
    pub fn for_page(
        id: String,
        series: Option<String>,
        playing: Option<String>,
        seasons: Vec<i64>,
        library_id: Option<String>,
    ) -> Self {
        Self {
            id,
            series,
            playing,
            seasons,
            library_id,
            backdrop_width: page_backdrop_width(),
        }
    }
}

/// A read, with the arguments of its own call.
enum Read {
    Title(TitleArguments),
    Playing(TitleArguments),
    Seasons(SeasonsArguments),
    Episodes(EpisodesArguments),
}

enum Answer {
    Title(Title),
    Playing(Title),
    Seasons(Vec<Season>),
    Episodes(i64, Vec<Episode>),
}

pub fn state(api: Api, arguments: &StateArguments) -> Result<TitleState, ApiError> {
    let reads = reads(arguments);
    let mut answers = at_once(&reads, |read| read.answer(api));
    // The caller renews the login for a rejected one, so that error goes before any other.
    let ended = |answer: &Result<_, ApiError>| answer.as_ref().is_err_and(ends_call);
    if let Some(ended) = answers.iter().position(ended) {
        answers.swap_remove(ended)?;
    }

    let (mut title, mut playing) = (None, None);
    let (mut seasons, mut episodes) = (Vec::new(), Vec::new());
    for answer in answers {
        match answer? {
            Answer::Title(read) => title = Some(Arc::new(read)),
            Answer::Playing(read) => playing = Some(Arc::new(read)),
            Answer::Seasons(read) => seasons = read,
            Answer::Episodes(season, read) => {
                episodes.push((season, read.into_iter().map(Arc::new).collect()));
            }
        }
    }
    Ok(TitleState {
        title: title.ok_or(ApiError::Invalid("The server returned no title."))?,
        playing,
        seasons,
        episodes,
    })
}

fn reads(arguments: &StateArguments) -> Vec<Read> {
    let library_id = || arguments.library_id.clone();
    let title = |id: &String| TitleArguments {
        id: id.clone(),
        library_id: library_id(),
        backdrop_width: arguments.backdrop_width,
    };
    let mut reads = vec![Read::Title(title(&arguments.id))];
    reads.extend(arguments.playing.iter().map(|id| Read::Playing(title(id))));
    if let Some(series) = &arguments.series {
        reads.push(Read::Seasons(SeasonsArguments {
            series_id: series.clone(),
            library_id: library_id(),
            native: true,
        }));
        let seasons = arguments.seasons.iter();
        reads.extend(seasons.map(|&season| {
            Read::Episodes(EpisodesArguments {
                series_id: series.clone(),
                season,
                // The page keeps those it has.
                season_id: None,
                library_id: library_id(),
                native: true,
            })
        }));
    }
    reads
}

impl Read {
    fn answer(&self, api: Api) -> Result<Answer, ApiError> {
        match self {
            Self::Title(arguments) => title(api, arguments).map(Answer::Title),
            Self::Playing(arguments) => title(api, arguments).map(Answer::Playing),
            Self::Seasons(arguments) => seasons(api, arguments).map(Answer::Seasons),
            Self::Episodes(arguments) => {
                let episodes = episodes(api, arguments)?;
                Ok(Answer::Episodes(arguments.season, episodes))
            }
        }
    }
}
