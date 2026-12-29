//! The filters after Search's field.

use crate::media::Media;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    /// Titles of the library: all, or one kind.
    Library(Media),
    /// What the library doesn't have and the viewer can request, movies and series.
    ToRequest,
}

impl Filter {
    pub fn label(self) -> &'static str {
        match self {
            Self::Library(media) => media.label(),
            Self::ToRequest => "Request",
        }
    }

    /// The server's name of the only kind that is searched for; None: all of them.
    pub fn kind(self) -> Option<&'static str> {
        match self {
            Self::Library(media) => media.kind(),
            Self::ToRequest => None,
        }
    }

    /// What of this filter is searched for can be requested at all.
    pub fn can_be_requested(self) -> bool {
        match self {
            Self::Library(media) => matches!(media, Media::All | Media::Movies | Media::Series),
            Self::ToRequest => true,
        }
    }
}

/// The kinds to choose from. Any video library offers both of its kinds, as TvSearchViewModel.kt does; music has none.
pub(super) fn offered(libraries: &[String], shows_audiobooks: bool) -> Vec<Media> {
    let has = |kinds: &[&str]| libraries.iter().any(|kind| kinds.contains(&kind.as_str()));
    let mut offered = vec![Media::All];
    if has(&[
        "movie", "movies", "video", "series", "show", "shows", "tv", "mixed",
    ]) {
        offered.extend([Media::Movies, Media::Series]);
    }
    if shows_audiobooks && has(&["audiobook", "audiobooks"]) {
        offered.push(Media::Audiobooks);
    }
    offered
}
