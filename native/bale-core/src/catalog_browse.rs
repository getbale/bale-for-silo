//! Catalog sort options, and the types of titles that a Movies or Series page shows.

use crate::dotnet;

// ---- Sort fields ----

pub const SCOPE_MOVIE: i32 = 0;
pub const SCOPE_SERIES: i32 = 1;
pub const SCOPE_EPISODE: i32 = 2;
pub const SCOPE_AUDIOBOOK: i32 = 3;
pub const SCOPE_EBOOK: i32 = 4;
pub const SCOPE_MANGA: i32 = 5;

pub const KIND_ANY: i32 = 0;
pub const KIND_ALL_VIDEO: i32 = 1;
pub const KIND_ONLY: i32 = 2;

pub const STYLE_ALPHABETICAL: i32 = 0;
pub const STYLE_CHRONOLOGICAL: i32 = 1;
pub const STYLE_LENGTH: i32 = 2;
pub const STYLE_MAGNITUDE: i32 = 3;
pub const STYLE_COUNT: i32 = 4;

const fn bit(scope: i32) -> u8 {
    1 << scope
}

const VIDEO: u8 = bit(SCOPE_MOVIE) | bit(SCOPE_SERIES) | bit(SCOPE_EPISODE);
const MEDIA: u8 = VIDEO | bit(SCOPE_AUDIOBOOK) | bit(SCOPE_EBOOK);
const MEDIA_AND_MANGA: u8 = MEDIA | bit(SCOPE_MANGA);

/// One catalog sort field.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub label: &'static str,
    pub wire: &'static str,
    pub descending_by_default: bool,
    pub personalized: bool,
    scopes: u8,
    pub style: i32,
    pub rating_source: Option<&'static str>,
}

const fn field(
    label: &'static str,
    wire: &'static str,
    descending_by_default: bool,
    personalized: bool,
    scopes: u8,
    style: i32,
    rating_source: Option<&'static str>,
) -> Field {
    Field {
        label,
        wire,
        descending_by_default,
        personalized,
        scopes,
        style,
        rating_source,
    }
}

pub const DATE_VIEWED: usize = 15;
pub const PLAYS: usize = 16;

/// Every field, in display order.
pub static FIELDS: [Field; 20] = [
    field(
        "Title",
        "title",
        false,
        false,
        MEDIA_AND_MANGA,
        STYLE_ALPHABETICAL,
        None,
    ),
    field(
        "Date Added",
        "added_at",
        true,
        false,
        MEDIA_AND_MANGA,
        STYLE_CHRONOLOGICAL,
        None,
    ),
    field(
        "Release Date",
        "release_date",
        true,
        false,
        MEDIA_AND_MANGA,
        STYLE_CHRONOLOGICAL,
        None,
    ),
    field(
        "Latest Episode Air Date",
        "last_air_date",
        true,
        false,
        bit(SCOPE_SERIES) | bit(SCOPE_EPISODE),
        STYLE_CHRONOLOGICAL,
        None,
    ),
    field(
        "Latest Episode Added",
        "latest_episode_added",
        true,
        false,
        bit(SCOPE_SERIES),
        STYLE_CHRONOLOGICAL,
        None,
    ),
    field(
        "Year",
        "year",
        true,
        false,
        MEDIA_AND_MANGA,
        STYLE_CHRONOLOGICAL,
        None,
    ),
    field(
        "Content Rating",
        "content_rating",
        false,
        false,
        VIDEO,
        STYLE_ALPHABETICAL,
        None,
    ),
    field(
        "Duration",
        "runtime",
        true,
        false,
        MEDIA,
        STYLE_LENGTH,
        None,
    ),
    field(
        "IMDb Rating",
        "rating_imdb",
        true,
        false,
        VIDEO,
        STYLE_MAGNITUDE,
        None,
    ),
    field(
        "TMDB Rating",
        "rating_tmdb",
        true,
        false,
        VIDEO,
        STYLE_MAGNITUDE,
        None,
    ),
    field(
        "RT Critic Rating",
        "rating_rt_critic",
        true,
        false,
        VIDEO,
        STYLE_MAGNITUDE,
        Some("rt_critic"),
    ),
    field(
        "RT Audience Rating",
        "rating_rt_audience",
        true,
        false,
        VIDEO,
        STYLE_MAGNITUDE,
        Some("rt_audience"),
    ),
    field(
        "Resolution",
        "resolution",
        true,
        false,
        VIDEO,
        STYLE_MAGNITUDE,
        None,
    ),
    field(
        "Bitrate",
        "bitrate",
        true,
        false,
        MEDIA,
        STYLE_MAGNITUDE,
        None,
    ),
    field(
        "Progress",
        "progress",
        true,
        true,
        MEDIA_AND_MANGA,
        STYLE_MAGNITUDE,
        None,
    ),
    field(
        "Date Viewed",
        "date_viewed",
        true,
        true,
        MEDIA_AND_MANGA,
        STYLE_CHRONOLOGICAL,
        None,
    ),
    field(
        "Plays",
        "plays",
        true,
        true,
        MEDIA_AND_MANGA,
        STYLE_COUNT,
        None,
    ),
    field(
        "Author",
        "author",
        false,
        false,
        bit(SCOPE_AUDIOBOOK) | bit(SCOPE_EBOOK) | bit(SCOPE_MANGA),
        STYLE_ALPHABETICAL,
        None,
    ),
    field(
        "Narrator",
        "narrator",
        false,
        false,
        bit(SCOPE_AUDIOBOOK),
        STYLE_ALPHABETICAL,
        None,
    ),
    field(
        "Series",
        "series",
        false,
        false,
        bit(SCOPE_AUDIOBOOK) | bit(SCOPE_EBOOK),
        STYLE_ALPHABETICAL,
        None,
    ),
];

/// What a list holds, which decides the fields it can be sorted by: a kind and, for `KIND_ONLY`, the scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relevance {
    pub kind: i32,
    pub scope: i32,
}

impl Relevance {
    const fn only(scope: i32) -> Self {
        Self {
            kind: KIND_ONLY,
            scope,
        }
    }

    const ALL_VIDEO: Self = Self {
        kind: KIND_ALL_VIDEO,
        scope: 0,
    };

    pub fn is_reading(self) -> bool {
        self.kind == KIND_ONLY && (self.scope == SCOPE_EBOOK || self.scope == SCOPE_MANGA)
    }
}

/// By a library's type; one of mixed types goes by the side it is opened on.
pub fn for_library(library_type: Option<&str>, media_scope: Option<&str>) -> Relevance {
    match dotnet::trim_lower(library_type).as_deref().unwrap_or("") {
        "movie" | "movies" | "film" => Relevance::only(SCOPE_MOVIE),
        "series" | "show" | "shows" | "tv" => Relevance::only(SCOPE_SERIES),
        "audiobook" | "audiobooks" => Relevance::only(SCOPE_AUDIOBOOK),
        "manga" => Relevance::only(SCOPE_MANGA),
        "ebook" | "ebooks" | "book" | "books" | "comic" | "comics" | "reading" => {
            Relevance::only(SCOPE_EBOOK)
        }
        _ => match dotnet::trim_lower(media_scope).as_deref() {
            Some("movie") => Relevance::only(SCOPE_MOVIE),
            Some("series") => Relevance::only(SCOPE_SERIES),
            _ => Relevance::ALL_VIDEO,
        },
    }
}

/// Any kind other than `KIND_ANY` and `KIND_ALL_VIDEO` reads as `KIND_ONLY`.
pub fn applies_to(field: &Field, relevance: Relevance) -> bool {
    match relevance.kind {
        KIND_ANY => true,
        KIND_ALL_VIDEO => field.scopes & VIDEO == VIDEO,
        _ => {
            (0..=SCOPE_MANGA).contains(&relevance.scope) && field.scopes & bit(relevance.scope) != 0
        }
    }
}

/// A field's name in the Sort menu.
pub fn label_for(index: usize, relevance: Relevance) -> &'static str {
    match index {
        DATE_VIEWED if relevance.is_reading() => "Date Read",
        PLAYS if relevance.is_reading() => "Reads",
        _ => FIELDS[index].label,
    }
}

/// An unknown style reads as magnitude.
pub fn direction_label(style: i32, descending: bool) -> &'static str {
    match (style, descending) {
        (STYLE_ALPHABETICAL, true) => "Z\u{2013}A",
        (STYLE_ALPHABETICAL, false) => "A\u{2013}Z",
        (STYLE_CHRONOLOGICAL, true) => "Newest",
        (STYLE_CHRONOLOGICAL, false) => "Oldest",
        (STYLE_LENGTH, true) => "Longest",
        (STYLE_LENGTH, false) => "Shortest",
        (STYLE_COUNT, true) => "Most",
        (STYLE_COUNT, false) => "Fewest",
        (_, true) => "Highest",
        (_, false) => "Lowest",
    }
}

/// The index of the field that is stored under this name, legacy aliases mapped.
pub fn from_wire(value: Option<&str>) -> Option<usize> {
    let normalized = dotnet::trim_lower(value).unwrap_or_default();
    let canonical = match normalized.as_str() {
        "sort_title" => "title",
        "recently_added" => "added_at",
        "rating" => "rating_imdb",
        other => other,
    };
    FIELDS.iter().position(|field| field.wire == canonical)
}

/// The fields to offer, as indices in display order. `keep`, the one in use, always stays listed.
pub fn options(
    relevance: Relevance,
    include_personalized: bool,
    shown_rating_sources: &[String],
    keep: Option<usize>,
) -> Vec<usize> {
    FIELDS
        .iter()
        .enumerate()
        .filter(|&(index, field)| {
            keep == Some(index)
                || ((include_personalized || !field.personalized)
                    && applies_to(field, relevance)
                    && field
                        .rating_source
                        .is_none_or(|source| shown_rating_sources.iter().any(|s| s == source)))
        })
        .map(|(index, _)| index)
        .collect()
}

// ---- Media scope ----

/// Whether a title's type belongs on a Movies- or Series-scoped page.
pub fn in_media_scope(media_scope: Option<&str>, kind: Option<&str>) -> bool {
    let lowered = dotnet::trim_lower(kind);
    match media_scope {
        Some("movie") => matches!(lowered.as_deref(), Some("movie" | "movies" | "film")),
        Some("series") => matches!(
            lowered.as_deref(),
            Some("series" | "show" | "shows" | "tv" | "episode")
        ),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relevance_for_library_types_and_sides() {
        assert_eq!(
            for_library(Some(" Movies "), None),
            Relevance::only(SCOPE_MOVIE)
        );
        assert_eq!(for_library(Some("TV"), None), Relevance::only(SCOPE_SERIES));
        assert_eq!(
            for_library(Some("comics"), None),
            Relevance::only(SCOPE_EBOOK)
        );
        assert_eq!(
            for_library(Some("mixed"), Some("SERIES")),
            Relevance::only(SCOPE_SERIES)
        );
        assert_eq!(for_library(None, Some("music")), Relevance::ALL_VIDEO);
        // U+0130 has no lowercase of one character, so it never becomes the "i" of "movie".
        assert_eq!(for_library(Some("mov\u{130}e"), None), Relevance::ALL_VIDEO);
    }

    #[test]
    fn from_wire_maps_aliases_and_unknowns() {
        assert_eq!(from_wire(Some(" Sort_Title ")), Some(0));
        assert_eq!(from_wire(Some("recently_added")), Some(1));
        assert_eq!(from_wire(Some("rating")), Some(8));
        assert_eq!(from_wire(Some("plays")), Some(PLAYS));
        assert_eq!(from_wire(Some("")), None);
        assert_eq!(from_wire(None), None);
    }

    #[test]
    fn options_respect_scope_personalization_rating_sources_and_keep() {
        let all_video = options(Relevance::ALL_VIDEO, false, &[], None);
        assert!(!all_video.contains(&3) && !all_video.contains(&4));
        assert!(!all_video.contains(&10) && !all_video.contains(&PLAYS));
        let shown = options(Relevance::ALL_VIDEO, true, &["rt_critic".into()], Some(18));
        assert!(shown.contains(&10) && !shown.contains(&11) && shown.contains(&PLAYS));
        assert!(shown.contains(&18), "kept field stays listed");
        assert_eq!(
            options(Relevance { kind: 2, scope: 99 }, true, &[], None),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn labels_for_reading_lists() {
        let ebook = Relevance::only(SCOPE_EBOOK);
        assert_eq!(label_for(DATE_VIEWED, ebook), "Date Read");
        assert_eq!(label_for(PLAYS, Relevance::only(SCOPE_MANGA)), "Reads");
        assert_eq!(
            label_for(
                PLAYS,
                Relevance {
                    kind: 3,
                    scope: SCOPE_EBOOK
                }
            ),
            "Plays"
        );
        assert_eq!(direction_label(STYLE_ALPHABETICAL, true), "Z\u{2013}A");
        assert_eq!(direction_label(42, false), "Lowest");
    }

    #[test]
    fn media_scope_matches_types() {
        assert!(in_media_scope(Some("movie"), Some(" Film ")));
        assert!(!in_media_scope(Some("movie"), None));
        assert!(
            in_media_scope(Some("Movie"), None),
            "scope compares ordinally"
        );
        assert!(in_media_scope(Some("series"), Some("EPISODE")));
        assert!(in_media_scope(None, None));
    }
}
