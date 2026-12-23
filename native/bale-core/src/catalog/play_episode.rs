//! The episode Play plays on a page of episodes, as the hero, Play's label and the synopsis reader show it.

use super::episodes::{Episode, episode_code, synopsis};
use super::title::Title;

#[derive(Clone, Copy, Debug)]
pub enum PlayEpisode<'a> {
    /// Its row in its season.
    Row(&'a Episode),
    /// Its own title, until its season is here: a page that an episode opened has read that first.
    Own(&'a Title),
}

impl<'a> PlayEpisode<'a> {
    pub fn id(self) -> &'a str {
        match self {
            Self::Row(episode) => &episode.content_id,
            Self::Own(title) => &title.content_id,
        }
    }

    pub fn title(self) -> &'a str {
        match self {
            Self::Row(episode) => &episode.title,
            Self::Own(title) => title.subtitle.as_deref().unwrap_or_default(),
        }
    }

    pub fn overview(self) -> Option<&'a str> {
        match self {
            Self::Row(episode) => episode.overview.as_deref(),
            Self::Own(title) => title.overview.as_deref(),
        }
    }

    pub fn synopsis(self) -> String {
        synopsis(Some(self.title()), self.overview())
    }

    /// "S01E02"; "E02" on a season's own page.
    pub fn code(self, with_season: bool) -> String {
        let (season, episode, end) = match self {
            Self::Row(row) => (
                Some(row.season_number),
                row.episode_number,
                row.episode_number_end,
            ),
            // Only the row knows that its file plays more than one.
            Self::Own(title) => (title.season_number, title.episode_number.unwrap_or(0), None),
        };
        episode_code(season.filter(|_| with_season), episode, end)
    }

    /// The last episode its file plays, when that is another one.
    pub fn number_end(self) -> Option<i64> {
        match self {
            Self::Row(episode) => episode.episode_number_end,
            Self::Own(_) => None,
        }
    }

    /// Where Play resumes.
    pub fn resume_seconds(self) -> Option<f64> {
        match self {
            Self::Row(episode) => episode.resume_seconds,
            Self::Own(title) => title.resume_seconds,
        }
    }

    pub fn duration_seconds(self) -> Option<f64> {
        match self {
            Self::Row(episode) => episode.duration_seconds,
            Self::Own(title) => title.duration_seconds,
        }
    }

    /// Its air date and length.
    pub fn facts(self) -> Vec<String> {
        match self {
            Self::Row(episode) => episode.facts(),
            Self::Own(title) => title.compact_episode_facts.clone().unwrap_or_default(),
        }
    }
}
