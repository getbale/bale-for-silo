//! The data of a page of cards, from the server's answer to what `bale_ui.dll` draws and C# asks about
//! (docs/rust-port.md, "Page data"). The exports are in `abi_page.rs`.
//!
//! A [`Page`] never changes: an edit makes a new one that shares the untouched cards.

pub mod address;
pub mod artwork;
mod badges;
pub mod card;
pub mod collections;
pub mod edits;
pub mod episode_gaps;
pub mod episodes;
pub mod grid;
pub mod grid_json;
pub mod grid_list;
pub mod hero;
pub mod landing;
pub mod landing_json;
pub mod metadata;
pub mod play_episode;
pub mod ratings;
pub mod rows;
pub mod shelves;
pub mod synopsis_reader;
pub mod title;
pub mod title_json;
pub mod wire;

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::calendar_calls::Month;
use crate::request_calls::{RequestDetailPage, RequestsPage};
use crate::skip_markers::MarkerTimeline;
use episode_gaps::EpisodeGap;
use episodes::{Episode, Season};
use landing::{Landing, Layout};
use rows::Row;
use title::Title;

/// An opened page. Usable from several threads at once: nothing in it changes.
#[derive(Debug)]
pub enum Page {
    Landing(Landing),
    Title(Arc<Title>),
    /// What only a title's page takes, so these answer no questions: a series' seasons, the episodes of one, and what
    /// is read after a Watched write.
    Seasons(Vec<Season>),
    Episodes(SeasonEpisodes),
    TitleState(Box<TitleState>),
    Calendar(Month),
    Requests(RequestsPage),
    /// A title that can be requested.
    RequestTitle(RequestDetailPage),
    /// No page of cards: the player takes these markers out (`bale_core_page_markers`), and they answer no questions.
    Markers(MarkerTimeline),
}

#[derive(Deserialize)]
struct TitleOptions {
    server: String,
}

/// A season's episodes, and those no file is here for.
#[derive(Clone, Debug, Default)]
pub struct SeasonEpisodes {
    pub episodes: Vec<Arc<Episode>>,
    pub gaps: Vec<Arc<EpisodeGap>>,
}

/// What a title's page takes from the server after something on it was marked watched.
#[derive(Debug)]
pub struct TitleState {
    pub title: Arc<Title>,
    /// The episode Play plays: the player starts at the position in its own title.
    pub playing: Option<Arc<Title>>,
    pub seasons: Vec<Season>,
    /// The episodes of the seasons that were asked for, by the season's number.
    pub episodes: Vec<(i64, Vec<Arc<Episode>>)>,
}

const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Page>();
};

impl Page {
    /// Opens the page `name` from the server's `answer`.
    pub fn open(name: &str, options: &[u8], answer: &[u8]) -> Result<Self, String> {
        let rows = match name {
            "title" => {
                let options: TitleOptions = argument(name, options)?;
                let title = Title::read(answer, &options.server).map_err(in_page(name))?;
                return Ok(Self::Title(Arc::new(title)));
            }
            "landing.sections" => {
                let options = argument(name, options)?;
                let answer: wire::SectionCollection = wire::read(answer).map_err(in_page(name))?;
                rows::from_sections(answer.sections.unwrap_or_default(), &options)
            }
            "landing.discover" => {
                let options = argument(name, options)?;
                rows::from_recommendations(wire::read(answer).map_err(in_page(name))?, &options)
            }
            _ => return Err(format!("unknown page {name}")),
        };
        Ok(Self::of_rows(rows))
    }

    pub fn of_rows(rows: Vec<Row>) -> Self {
        Self::Landing(Landing {
            rows,
            layout: Layout::Rows,
        })
    }

    /// Answers the question `name` with JSON.
    pub fn call(&self, name: &str, input: &[u8]) -> Result<Vec<u8>, String> {
        let answer = match self {
            Self::Landing(landing) => landing.answer(name, input),
            Self::Title(title) => title.answer(name, input),
            Self::Seasons(_) | Self::Episodes(_) | Self::TitleState(_) | Self::Markers(_) => None,
            Self::Calendar(month) => month.answer(name, input),
            Self::Requests(page) => page.answer(name, input),
            Self::RequestTitle(title) => title.answer(name, input),
        };
        answer.unwrap_or_else(|| Err(format!("unknown question {name}")))
    }

    /// A new page with the edit `name` applied. `other` is a page the edit takes cards or a title from.
    pub fn edit(&self, other: Option<&Self>, name: &str, input: &[u8]) -> Result<Self, String> {
        let edited = match (self, other) {
            (Self::Landing(landing), None) => landing
                .edit(None, name, input)
                .map(|edited| edited.map(Self::Landing)),
            (Self::Landing(landing), Some(Self::Landing(other))) => landing
                .edit(Some(other), name, input)
                .map(|edited| edited.map(Self::Landing)),
            (Self::Calendar(month), None) => month
                .edit(name, input)
                .map(|edited| edited.map(Self::Calendar)),
            (Self::Requests(page), Some(Self::RequestTitle(title))) => page
                .edit(title, name, input)
                .map(|edited| edited.map(Self::Requests)),
            (Self::RequestTitle(title), None) => title
                .edit(name, input)
                .map(|edited| edited.map(Self::RequestTitle)),
            (Self::TitleState(state), None) => return state.own_page(name),
            (Self::Title(title), None) if name == "markers" => {
                let file: Option<String> = argument(name, input)?;
                return Ok(Self::Markers(title.markers(file.as_deref())));
            }
            _ => None,
        };
        edited.unwrap_or_else(|| Err(format!("unknown edit {name}")))
    }
}

impl TitleState {
    /// One of its titles as a page of its own, which C# keeps with the title's record.
    fn own_page(&self, name: &str) -> Result<Page, String> {
        let title = match name {
            "title" => Some(&self.title),
            "playing" => self.playing.as_ref(),
            _ => return Err(format!("unknown edit {name}")),
        };
        let title = title.ok_or_else(|| format!("the state has no {name}"))?;
        Ok(Page::Title(Arc::clone(title)))
    }
}

fn in_page(name: &str) -> impl Fn(String) -> String {
    move |message| format!("{name}: {message}")
}

/// Reads an argument C# wrote. serde_json's messages quote unexpected input, so only the place is reported.
pub(crate) fn argument<T: DeserializeOwned>(name: &str, input: &[u8]) -> Result<T, String> {
    serde_json::from_slice(input).map_err(|error| {
        let (line, column) = (error.line(), error.column());
        format!("{name}: argument is not valid JSON for this call (line {line}, column {column})")
    })
}

pub(crate) fn answer<I: DeserializeOwned, O: Serialize>(
    name: &str,
    input: &[u8],
    question: impl FnOnce(I) -> O,
) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&question(argument(name, input)?))
        .map_err(|_| format!("{name}: result could not be serialised"))
}

#[cfg(test)]
mod tests;
