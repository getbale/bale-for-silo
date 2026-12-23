//! What a title's type means for its page (ui-pages.md B.1 "Other item types", decisions #42; `Playability` in C#). A
//! type that nothing here names, also one Bale doesn't know, has a movie's page.

use super::Title;
use crate::dotnet::trim_lower;

/// The series page an episode or a season opens instead of its own (PM-Series-1).
#[derive(Debug, PartialEq)]
pub struct SeriesEntry<'a> {
    pub series_id: &'a str,
    pub season: i64,
    /// The episode, unless a season opens it.
    pub episode_id: Option<&'a str>,
}

impl Title {
    pub fn is_series(&self) -> bool {
        self.kind == "series"
    }

    /// Play plays one of its episodes.
    pub fn plays_episodes(&self) -> bool {
        matches!(self.kind.as_str(), "series" | "season")
    }

    /// Every type but audiobooks, whose playback isn't built yet (decisions #41).
    pub fn can_play(&self) -> bool {
        !matches!(self.normal_kind().as_str(), "audiobook" | "audiobooks")
    }

    /// Whether its page has the cast, the trailers, related titles and the details.
    pub fn has_supporting_sections(&self) -> bool {
        !matches!(self.kind.as_str(), "audiobook" | "audiobooks") && self.normal_kind() != "episode"
    }

    /// Whether its page asks for the collections it is in.
    pub fn asks_for_collections(&self) -> bool {
        self.has_supporting_sections() && matches!(self.normal_kind().as_str(), "movie" | "series")
    }

    /// None for a title that is its own page, and for one that can't name its series: that one stays
    /// (TvItemDetailScreen.tvSeriesDetailRedirect).
    pub fn series_entry(&self) -> Option<SeriesEntry<'_>> {
        let is_episode = self.kind == "episode";
        let series_id = self.series_id.as_deref().map(str::trim);
        let series_id = series_id.filter(|id| !id.is_empty() && *id != self.content_id)?;
        (is_episode || self.kind == "season").then_some(SeriesEntry {
            series_id,
            season: self.season_number?,
            episode_id: is_episode.then_some(&self.content_id),
        })
    }

    /// The type without the case and the space some servers send around it.
    pub fn normal_kind(&self) -> String {
        trim_lower(Some(&self.kind)).unwrap_or_default()
    }
}
