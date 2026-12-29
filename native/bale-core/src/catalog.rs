//! The data of a page of cards, from the server's answer to what `bale-ui` draws and the pages ask
//! about (docs/rust-port.md, "Page data").
//!
//! The data of a page never changes: an edit makes new data that shares the untouched cards.

pub mod address;
pub mod artwork;
pub mod badges;
#[cfg(test)]
mod by_name;
pub mod card;
pub mod collections;
pub mod edits;
pub mod episode_gaps;
pub mod episodes;
pub mod face;
pub mod grid;
#[cfg(any(test, feature = "test-server"))]
pub mod grid_json;
pub mod grid_list;
pub mod hero;
pub mod landing;
pub mod landing_detail;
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

use episode_gaps::EpisodeGap;
use episodes::{Episode, Season};
use title::Title;

#[cfg(test)]
pub(crate) use by_name::{Page, answer, argument};

/// A season's episodes, and those no file is here for.
#[derive(Clone, Debug, Default)]
pub struct SeasonEpisodes {
    pub episodes: Vec<Arc<Episode>>,
    pub gaps: Vec<Arc<EpisodeGap>>,
}

/// What a title's page takes from the server after something on it was marked watched.
#[derive(Clone, Debug)]
pub struct TitleState {
    pub title: Arc<Title>,
    /// The episode Play plays: the player starts at the position in its own title.
    pub playing: Option<Arc<Title>>,
    pub seasons: Vec<Season>,
    /// The episodes of the seasons that were asked for, by the season's number.
    pub episodes: Vec<(i64, Vec<Arc<Episode>>)>,
}

#[cfg(test)]
mod tests;
