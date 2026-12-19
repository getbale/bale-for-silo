//! Catalog sort options, grid paging state and library browse state (`Browse/CatalogSort.cs`,
//! `CatalogGrid.cs`, `LibraryBrowseState.cs`).
//!
//! Only ids and paging flags live here: the cards themselves (Kiota models), continuations and
//! error messages stay in C#, which keeps them in step with the flags this state reports. Ids are
//! UTF-16 code units so the de-duplication matches .NET's ordinal comparer exactly, even for text
//! that isn't valid Unicode.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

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

/// One catalog sort field (`CatalogSortField`).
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

/// Every field, in display order (`CatalogSortField.All`).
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

/// A sort relevance as C# sends it: the kind and, for `Only`, the scope (enum values as ints).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

    /// `IsReading`.
    pub fn is_reading(self) -> bool {
        self.kind == KIND_ONLY && (self.scope == SCOPE_EBOOK || self.scope == SCOPE_MANGA)
    }
}

/// `CatalogSortRelevance.ForLibrary`.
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

/// `AppliesTo`. Any kind other than Any/AllVideo reads as Only, as the C# switch does.
pub fn applies_to(field: &Field, relevance: Relevance) -> bool {
    match relevance.kind {
        KIND_ANY => true,
        KIND_ALL_VIDEO => field.scopes & VIDEO == VIDEO,
        _ => {
            (0..=SCOPE_MANGA).contains(&relevance.scope) && field.scopes & bit(relevance.scope) != 0
        }
    }
}

/// `LabelFor`.
pub fn label_for(index: usize, relevance: Relevance) -> &'static str {
    match index {
        DATE_VIEWED if relevance.is_reading() => "Date Read",
        PLAYS if relevance.is_reading() => "Reads",
        _ => FIELDS[index].label,
    }
}

/// `DirectionLabel`: an unknown style reads as magnitude, as the C# default arm does.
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

/// `FromWire`: the index of the field, legacy aliases mapped.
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

/// `Options`: indices in display order. `shown_rating_sources` holds the rating sources C#'s set
/// contains (C# asks its own set, so its comparer decides).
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

// ---- JSON calls ----

#[derive(Debug, Serialize)]
pub struct FieldDto {
    pub label: &'static str,
    pub wire: &'static str,
    pub descending_by_default: bool,
    pub personalized: bool,
    pub direction_style: i32,
    pub rating_source: Option<&'static str>,
}

pub fn fields() -> Vec<FieldDto> {
    FIELDS
        .iter()
        .map(|f| FieldDto {
            label: f.label,
            wire: f.wire,
            descending_by_default: f.descending_by_default,
            personalized: f.personalized,
            direction_style: f.style,
            rating_source: f.rating_source,
        })
        .collect()
}

#[derive(Debug, Deserialize)]
pub struct ForLibraryArgs {
    pub library_type: Option<String>,
    pub media_scope: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FromWireArgs {
    pub value: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FieldRelevanceArgs {
    pub index: usize,
    pub kind: i32,
    pub scope: i32,
}

#[derive(Debug, Deserialize)]
pub struct DirectionArgs {
    pub style: i32,
    pub descending: bool,
}

#[derive(Debug, Deserialize)]
pub struct OptionsArgs {
    pub kind: i32,
    pub scope: i32,
    pub include_personalized: bool,
    pub shown_rating_sources: Vec<String>,
    pub keep: Option<usize>,
}

/// An index C# took from `fields()`; any other index panics, which the boundary reports as an error.
pub fn applies_to_call(args: &FieldRelevanceArgs) -> bool {
    applies_to(
        &FIELDS[args.index],
        Relevance {
            kind: args.kind,
            scope: args.scope,
        },
    )
}

pub fn label_for_call(args: &FieldRelevanceArgs) -> &'static str {
    let _ = &FIELDS[args.index];
    label_for(
        args.index,
        Relevance {
            kind: args.kind,
            scope: args.scope,
        },
    )
}

pub fn options_call(args: &OptionsArgs) -> Vec<usize> {
    options(
        Relevance {
            kind: args.kind,
            scope: args.scope,
        },
        args.include_personalized,
        &args.shown_rating_sources,
        args.keep,
    )
}

// ---- Paging state ----

/// `SectionBrowseSource.MatchesMediaScope`, on UTF-16 text; null is `None`.
pub fn matches_media_scope(media_scope: Option<&[u16]>, kind: Option<&[u16]>) -> bool {
    let lowered = kind.map(|k| dotnet::lower(String::from_utf16_lossy(k).trim()));
    match media_scope.map(String::from_utf16_lossy).as_deref() {
        Some("movie") => matches!(lowered.as_deref(), Some("movie" | "movies" | "film")),
        Some("series") => matches!(
            lowered.as_deref(),
            Some("series" | "show" | "shows" | "tv" | "episode")
        ),
        _ => true,
    }
}

/// Ordered ids plus the de-duplication set. The set only grows between `clear` calls: a replaced
/// card keeps its old id in the set, as the C# `HashSet` does.
#[derive(Debug, Default)]
struct IdList {
    order: Vec<Vec<u16>>,
    seen: HashSet<Vec<u16>>,
}

impl IdList {
    fn clear(&mut self) {
        self.order.clear();
        self.seen.clear();
    }

    fn add_unique(&mut self, ids: &[&[u16]], added: &mut [u8]) {
        for (id, slot) in ids.iter().zip(added.iter_mut()) {
            let new = self.seen.insert(id.to_vec());
            if new {
                self.order.push(id.to_vec());
            }
            *slot = u8::from(new);
        }
    }

    fn add_all(&mut self, ids: &[&[u16]], added: &mut [u8]) {
        for (id, slot) in ids.iter().zip(added.iter_mut()) {
            self.order.push(id.to_vec());
            *slot = 1;
        }
    }

    fn index_of(&self, id: &[u16]) -> i32 {
        self.order
            .iter()
            .position(|item| item.as_slice() == id)
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1)
    }

    fn replace(&mut self, index: i32, id: &[u16]) {
        if let Some(slot) = usize::try_from(index)
            .ok()
            .and_then(|i| self.order.get_mut(i))
        {
            *slot = id.to_vec();
        }
    }
}

/// What C# reads back after each call on a `CatalogGridResults`.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CatalogGridSnapshot {
    pub generation: i32,
    pub count: i32,
    pub has_continuation: u8,
    pub has_loaded: u8,
    pub is_loading: u8,
    pub unavailable: u8,
    pub error: u8,
    pub load_more_error: u8,
    pub has_collection_sections: u8,
    pub pad: u8,
}

/// Fail outcomes: rejected (stale), accepted with no message to keep, accepted and the C# side
/// keeps `errorMessage` (the full-load error).
pub const FAIL_STALE: u8 = 0;
pub const FAIL_ACCEPTED: u8 = 1;
pub const FAIL_ERROR_SET: u8 = 2;

/// `CatalogGridResults` without the cards.
#[derive(Debug, Default)]
pub struct CatalogGrid {
    ids: IdList,
    generation: i32,
    collection_sections: bool,
    has_continuation: bool,
    has_loaded: bool,
    is_loading: bool,
    unavailable: bool,
    error: bool,
    load_more_error: bool,
}

impl CatalogGrid {
    pub fn snapshot(&self) -> CatalogGridSnapshot {
        CatalogGridSnapshot {
            generation: self.generation,
            count: i32::try_from(self.ids.order.len()).unwrap_or(i32::MAX),
            has_continuation: u8::from(self.has_continuation),
            has_loaded: u8::from(self.has_loaded),
            is_loading: u8::from(self.is_loading),
            unavailable: u8::from(self.unavailable),
            error: u8::from(self.error),
            load_more_error: u8::from(self.load_more_error),
            has_collection_sections: u8::from(self.collection_sections),
            pad: 0,
        }
    }

    fn has_more(&self) -> bool {
        self.has_continuation && !self.unavailable
    }

    pub fn begin(&mut self) -> i32 {
        self.generation = self.generation.wrapping_add(1);
        self.ids.clear();
        self.collection_sections = false;
        self.has_continuation = false;
        self.has_loaded = false;
        self.unavailable = false;
        self.error = false;
        self.load_more_error = false;
        self.is_loading = true;
        self.generation
    }

    pub fn begin_more(&mut self, retry: bool) -> bool {
        if self.is_loading || !self.has_more() || (self.load_more_error && !retry) {
            return false;
        }
        self.is_loading = true;
        self.load_more_error = false;
        true
    }

    /// `Apply`: `added[i]` says whether card `i` joined the list.
    pub fn apply(
        &mut self,
        generation: i32,
        append: bool,
        ids: &[&[u16]],
        collection_sections: bool,
        has_continuation: bool,
        added: &mut [u8],
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        let before = self.ids.order.len();
        self.collection_sections = collection_sections;
        if collection_sections {
            self.ids.add_all(ids, added);
        } else {
            self.ids.add_unique(ids, added);
        }
        self.has_continuation = has_continuation;
        self.is_loading = false;
        self.has_loaded = true;
        self.error = false;
        self.load_more_error = append && has_continuation && before == self.ids.order.len();
        true
    }

    pub fn fail(&mut self, generation: i32, append: bool, not_found: bool) -> u8 {
        if generation != self.generation {
            return FAIL_STALE;
        }
        self.is_loading = false;
        self.unavailable = not_found;
        if not_found {
            self.has_continuation = false;
        } else if append {
            self.load_more_error = true;
        } else {
            self.error = true;
            return FAIL_ERROR_SET;
        }
        FAIL_ACCEPTED
    }

    pub fn index_of(&self, id: &[u16]) -> i32 {
        self.ids.index_of(id)
    }

    pub fn replace(&mut self, index: i32, id: &[u16]) {
        self.ids.replace(index, id);
    }

    pub fn stop_loading(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.is_loading = false;
    }
}

/// What C# reads back after each call on a `LibraryBrowseState`. `library_has_items`: 0 null,
/// 1 false, 2 true.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LibraryBrowseSnapshot {
    pub generation: i32,
    pub count: i32,
    pub has_query: u8,
    pub has_continuation: u8,
    pub is_loading: u8,
    pub is_loading_more: u8,
    pub error: u8,
    pub library_has_items: u8,
    pub pad0: u8,
    pub pad1: u8,
}

/// `LibraryBrowseState` without the cards, query, continuation or error text.
#[derive(Debug, Default)]
pub struct LibraryBrowse {
    ids: IdList,
    generation: i32,
    has_query: bool,
    has_continuation: bool,
    is_loading: bool,
    is_loading_more: bool,
    error: bool,
    library_has_items: u8,
}

impl LibraryBrowse {
    pub fn snapshot(&self) -> LibraryBrowseSnapshot {
        LibraryBrowseSnapshot {
            generation: self.generation,
            count: i32::try_from(self.ids.order.len()).unwrap_or(i32::MAX),
            has_query: u8::from(self.has_query),
            has_continuation: u8::from(self.has_continuation),
            is_loading: u8::from(self.is_loading),
            is_loading_more: u8::from(self.is_loading_more),
            error: u8::from(self.error),
            library_has_items: self.library_has_items,
            pad0: 0,
            pad1: 0,
        }
    }

    pub fn begin(&mut self) -> i32 {
        self.generation = self.generation.wrapping_add(1);
        self.has_query = true;
        self.ids.clear();
        self.has_continuation = false;
        self.error = false;
        self.library_has_items = 0;
        self.is_loading = true;
        self.is_loading_more = false;
        self.generation
    }

    pub fn begin_more(&mut self) -> bool {
        if !self.has_query
            || !self.has_continuation
            || self.is_loading
            || self.is_loading_more
            || self.error
        {
            return false;
        }
        self.is_loading_more = true;
        true
    }

    pub fn apply(
        &mut self,
        generation: i32,
        append: bool,
        ids: &[&[u16]],
        has_continuation: bool,
        library_has_items: u8,
        added: &mut [u8],
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.ids.add_unique(ids, added);
        self.has_continuation = has_continuation;
        if !append {
            self.library_has_items = library_has_items.min(2);
        }
        self.is_loading = false;
        self.is_loading_more = false;
        self.error = false;
        true
    }

    pub fn fail(&mut self, generation: i32) -> bool {
        if generation != self.generation {
            return false;
        }
        self.is_loading = false;
        self.is_loading_more = false;
        self.error = true;
        true
    }

    pub fn index_of(&self, id: &[u16]) -> i32 {
        self.ids.index_of(id)
    }
}

// ---- Layout and navigation ----

pub const LAYOUT_OK: i32 = 0;
pub const LAYOUT_DIVIDE_BY_ZERO: i32 = 1;
pub const LAYOUT_OVERFLOW: i32 = 2;
pub const LAYOUT_CLAMP_RANGE: i32 = 3;
pub const LAYOUT_COLUMNS_RANGE: i32 = 4;

/// `CatalogGridLayout.RestingOffset`. Errors are the exceptions .NET throws: integer division by
/// zero or overflow, and `Math.Clamp` with min above max (`first`/`last` are then returned).
pub fn resting_offset(
    index: i32,
    count: i32,
    columns: i32,
    pitch: f64,
    lead: f64,
    current: f64,
    destination: Option<f64>,
) -> Result<f64, (i32, i32, i32)> {
    let divide = |a: i32| match a.checked_div(columns) {
        Some(v) => Ok(v),
        None if columns == 0 => Err((LAYOUT_DIVIDE_BY_ZERO, 0, 0)),
        None => Err((LAYOUT_OVERFLOW, 0, 0)),
    };
    let row = divide(index)?;
    let last_row = divide(count.wrapping_sub(1))?;
    let first = 0.max(row.wrapping_sub(1));
    let last = row.min(0.max(last_row.wrapping_sub(1)));
    let current_row = ((destination.unwrap_or(current) - lead) / pitch).round();
    if first > last {
        return Err((LAYOUT_CLAMP_RANGE, first, last));
    }
    let (min, max) = (f64::from(first), f64::from(last));
    let clamped = if current_row < min {
        min
    } else if current_row > max {
        max
    } else {
        current_row
    };
    Ok(lead + clamped * pitch)
}

/// `CatalogGridLayout.Measure`: `(item_width, card_width)`, or `None` for columns <= 0.
pub fn measure(available_width: f64, columns: i32, item_margin: f64) -> Option<(f64, f64)> {
    if columns <= 0 {
        return None;
    }
    let item_width = dotnet::dotnet_max(
        item_margin + 1.0,
        (available_width / f64::from(columns)).floor(),
    );
    Some((item_width, item_width - item_margin))
}

pub const LEFT: i32 = 0;
pub const RIGHT: i32 = 1;
pub const UP: i32 = 2;
pub const DOWN: i32 = 3;

/// `CatalogGridNavigation.Move`.
pub fn move_focus(index: i32, count: i32, columns: i32, direction: i32) -> i32 {
    if columns <= 0 || index < 0 || index >= count {
        return index;
    }
    let target = match direction {
        LEFT if index % columns > 0 => index - 1,
        RIGHT if index % columns < columns - 1 => index + 1,
        UP => index.wrapping_sub(columns),
        DOWN => index.wrapping_add(columns),
        _ => index,
    };
    if target >= 0 && target < count {
        target
    } else {
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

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
        // .NET leaves U+0130 as is, so it never lowercases into "movie".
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
    fn grid_dedupes_fences_and_pauses_empty_pages() {
        let mut grid = CatalogGrid::default();
        let generation = grid.begin();
        let (a, b) = (u("a"), u("b"));
        let mut added = [0u8; 3];
        assert!(grid.apply(generation, false, &[&a, &b, &a], false, true, &mut added));
        assert_eq!(added, [1, 1, 0]);
        assert!(grid.begin_more(false));
        let mut added = [0u8; 1];
        assert!(grid.apply(generation, true, &[&a], false, true, &mut added));
        assert_eq!(grid.snapshot().load_more_error, 1);
        assert!(!grid.begin_more(false));
        assert!(grid.begin_more(true));
        grid.stop_loading();
        assert!(!grid.apply(generation, true, &[&b], false, false, &mut added));
        assert_eq!(grid.fail(generation, false, false), FAIL_STALE);
        assert_eq!(grid.snapshot().count, 2);
    }

    #[test]
    fn grid_collections_keep_duplicates_and_replace_keeps_seen_ids() {
        let mut grid = CatalogGrid::default();
        let generation = grid.begin();
        let (a, z) = (u("a"), u("z"));
        let mut added = [0u8; 2];
        assert!(grid.apply(generation, false, &[&a, &a], true, false, &mut added));
        assert_eq!(added, [1, 1]);
        grid.replace(0, &z);
        assert_eq!(grid.index_of(&z), 0);
        assert_eq!(grid.index_of(&a), 1);
        grid.replace(5, &z);
        grid.replace(-1, &z);
        assert_eq!(grid.fail(generation, false, true), FAIL_ACCEPTED);
        assert_eq!(grid.snapshot().unavailable, 1);
        assert!(!grid.begin_more(true));
    }

    #[test]
    fn grid_ids_compare_as_utf16_units() {
        let mut grid = CatalogGrid::default();
        let generation = grid.begin();
        // Two different lone surrogates must stay two ids (lossy UTF-8 would merge them).
        let (x, y) = (vec![0xD800u16], vec![0xD801u16]);
        let mut added = [0u8; 2];
        grid.apply(generation, false, &[&x, &y], false, false, &mut added);
        assert_eq!(added, [1, 1]);
    }

    #[test]
    fn library_state_tracks_items_flags_and_errors() {
        let mut state = LibraryBrowse::default();
        assert!(!state.begin_more());
        let generation = state.begin();
        let a = u("a");
        let mut added = [0u8; 1];
        assert!(state.apply(generation, false, &[&a], true, 1, &mut added));
        assert_eq!(state.snapshot().library_has_items, 1);
        assert!(state.begin_more());
        assert!(!state.begin_more());
        assert!(state.apply(generation, true, &[&a], true, 2, &mut added));
        assert_eq!(added, [0]);
        assert_eq!(
            state.snapshot().library_has_items,
            1,
            "append keeps the first answer"
        );
        assert!(state.begin_more());
        assert!(state.fail(generation));
        assert!(!state.begin_more());
        assert!(!state.fail(generation + 1));
    }

    #[test]
    fn layout_and_navigation_edges() {
        assert_eq!(
            resting_offset(0, 10, 0, 1.0, 0.0, 0.0, None),
            Err((LAYOUT_DIVIDE_BY_ZERO, 0, 0))
        );
        assert_eq!(
            resting_offset(i32::MIN, 10, -1, 1.0, 0.0, 0.0, None),
            Err((LAYOUT_OVERFLOW, 0, 0))
        );
        assert_eq!(
            resting_offset(25, 10, 5, 1.0, 0.0, 0.0, None),
            Err((LAYOUT_CLAMP_RANGE, 4, 0))
        );
        assert_eq!(
            resting_offset(7, 20, 5, 100.0, 10.0, 260.0, None),
            Ok(110.0)
        );
        assert!(
            resting_offset(7, 20, 5, 100.0, 10.0, f64::NAN, None)
                .unwrap()
                .is_nan()
        );
        assert_eq!(measure(1000.0, 0, 10.0), None);
        assert_eq!(measure(1003.0, 6, 10.0), Some((167.0, 157.0)));
        assert_eq!(move_focus(4, 10, 5, RIGHT), 4);
        assert_eq!(move_focus(5, 10, 5, LEFT), 5);
        assert_eq!(move_focus(8, 10, 5, DOWN), 8);
        assert_eq!(move_focus(i32::MAX - 1, i32::MAX, 5, DOWN), i32::MAX - 1);
    }

    #[test]
    fn media_scope_matches_types() {
        let movie = u("movie");
        assert!(matches_media_scope(Some(&movie), Some(&u(" Film "))));
        assert!(!matches_media_scope(Some(&movie), None));
        assert!(
            matches_media_scope(Some(&u("Movie")), None),
            "scope compares ordinally"
        );
        assert!(matches_media_scope(Some(&u("series")), Some(&u("EPISODE"))));
        assert!(matches_media_scope(None, None));
    }
}
