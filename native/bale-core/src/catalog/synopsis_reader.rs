//! The full text behind a title page's synopsis (in C#: `TitleDrawingReference.Reader`).

use serde::Serialize;

use super::metadata::Metadata;
use super::play_episode::PlayEpisode;
use super::title::Title;
use crate::dotnet::non_empty;

/// Serializes as C# reads it (`SynopsisReaderContent`).
#[derive(Debug, PartialEq, Serialize)]
pub struct ReaderContent<'a> {
    pub title: &'a str,
    /// The metadata line as text.
    pub facts: Option<String>,
    pub tagline: Option<&'a str>,
    pub synopsis: &'a str,
}

/// Of the title, or of the episode its hero shows; None when there is nothing to read.
pub fn reader_content<'a>(
    title: &'a Title,
    episode: Option<PlayEpisode<'a>>,
) -> Option<ReaderContent<'a>> {
    let overview = episode.map_or(title.overview.as_deref(), PlayEpisode::overview);
    let own_title = title
        .subtitle
        .as_deref()
        .filter(|_| title.kind == "episode");
    let facts = Metadata::of_title(title, episode).plain_text();
    Some(ReaderContent {
        title: match episode {
            Some(episode) => episode.title(),
            None => non_empty(own_title).unwrap_or(&title.title),
        },
        facts: non_empty(Some(&facts)).map(str::to_owned),
        // It belongs to the series.
        tagline: non_empty(title.tagline.as_deref()).filter(|_| episode.is_none()),
        synopsis: non_empty(overview)?,
    })
}
