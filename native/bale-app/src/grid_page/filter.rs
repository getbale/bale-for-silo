//! Sort and Filter of a grid page (TvLibraryDetailViewModel.kt TvLibrarySortOption, TvLibraryBrowseFacets.kt). The state is
//! bale-core's [`Filter`], whose JSON is also how a library's choices are kept (BrowsePrefsStore.kt); its values are always in
//! one order, so two equal choices are equal.

use bale_core::catalog_browse::{self, FIELDS, KIND_ANY, Relevance};
use bale_core::dotnet::ordinal_cmp;
use bale_core::grid_calls::{Facets, Filter};
use serde::Deserialize;

use super::source::Source;

/// The A–Z column's entries (ui-pages.md B.2 item 3).
pub const LETTERS: usize = 28;

/// The name prefix of an entry: none for All, `#` for titles that start with no letter.
pub fn letter_prefix(entry: usize) -> Option<String> {
    match entry {
        1 => Some("#".to_owned()),
        2..LETTERS => Some(char::from(b'A' + (entry - 2) as u8).to_string()),
        _ => None,
    }
}

/// The entry of a name prefix.
pub fn letter_of(prefix: Option<&str>) -> usize {
    match prefix.map(str::as_bytes) {
        Some(b"#") => 1,
        Some([letter @ b'A'..=b'Z']) => 2 + usize::from(letter - b'A'),
        _ => 0,
    }
}

/// How a list is sorted that wasn't told otherwise.
pub fn by_date_added() -> Filter {
    sorted("added_at")
}

/// The order the server keeps the list in.
pub fn keeping_order() -> Filter {
    sorted("")
}

fn sorted(field: &str) -> Filter {
    Filter {
        sort: field.to_owned(),
        descending: true,
        match_all: true,
        facets: Default::default(),
    }
}

/// An entry of the Sort menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortOption {
    pub label: &'static str,
    /// The server's name of the field; empty for the list's own order.
    pub field: &'static str,
    descending_by_default: bool,
}

/// The entries for a page. `shown_ratings`: the rating sources the server shows. The field it is sorted by now is always one.
pub fn sort_options(source: &Source, filter: &Filter, shown_ratings: &[String]) -> Vec<SortOption> {
    let relevance = match source {
        // Across libraries: every field.
        Source::Personal { .. } => Relevance {
            kind: KIND_ANY,
            scope: 0,
        },
        _ => catalog_browse::for_library(source.controls_type(), None),
    };
    // Collections and saved lists are sorted without a viewer, so not by what they watched.
    let of_viewer = source.is_library();
    let now = catalog_browse::from_wire(Some(&filter.sort));
    let fields = catalog_browse::options(relevance, of_viewer, shown_ratings, now);
    let fields = fields.into_iter().map(|index| SortOption {
        label: catalog_browse::label_for(index, relevance),
        field: FIELDS[index].wire,
        descending_by_default: FIELDS[index].descending_by_default,
    });
    let own_order = own_order(source).map(|label| SortOption {
        label,
        field: "",
        descending_by_default: false,
    });
    own_order.into_iter().chain(fields).collect()
}

/// What a list that has an order of its own calls it.
fn own_order(source: &Source) -> Option<&'static str> {
    match source {
        Source::Personal { .. } => Some("Recently Saved"),
        Source::Collection { .. } => Some("Collection Order"),
        _ => None,
    }
}

/// What the page is sorted by, and in which direction.
pub fn sort_labels(source: &Source, filter: &Filter) -> (&'static str, &'static str) {
    match catalog_browse::from_wire(Some(&filter.sort)) {
        Some(index) => (
            FIELDS[index].label,
            catalog_browse::direction_label(FIELDS[index].style, filter.descending),
        ),
        None => (own_order(source).unwrap_or_default(), "Default"),
    }
}

/// The filter after an entry was chosen; the one it is sorted by already turns around.
pub fn sorted_by(filter: &Filter, option: &SortOption) -> Filter {
    let is_same = filter.sort == option.field;
    if is_same && option.field.is_empty() {
        return filter.clone();
    }
    Filter {
        sort: option.field.to_owned(),
        descending: match is_same {
            true => !filter.descending,
            false => option.descending_by_default,
        },
        ..filter.clone()
    }
}

/// A dimension of the Filter menu, in the menu's order. The names are the ones the choices are kept under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facet {
    Genre,
    Author,
    Narrator,
    Series,
    Decade,
    WatchStatus,
    ContentRating,
    Resolution,
    DynamicRange,
    Studio,
    Network,
    Country,
    AudioLanguage,
    SubtitleLanguage,
    OriginalLanguage,
}

/// A value of a facet, and what the menu calls it.
type Choice = (String, String);

impl Facet {
    const AUDIOBOOKS: [Self; 6] = [
        Self::Genre,
        Self::Author,
        Self::Narrator,
        Self::Series,
        Self::Decade,
        Self::WatchStatus,
    ];
    const VIDEOS: [Self; 12] = [
        Self::Genre,
        Self::Decade,
        Self::WatchStatus,
        Self::ContentRating,
        Self::Resolution,
        Self::DynamicRange,
        Self::Studio,
        Self::Network,
        Self::Country,
        Self::AudioLanguage,
        Self::SubtitleLanguage,
        Self::OriginalLanguage,
    ];

    pub fn of_type(media_type: Option<&str>) -> &'static [Self] {
        match media_type {
            Some("audiobook") => &Self::AUDIOBOOKS,
            _ => &Self::VIDEOS,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Genre => "Genre",
            Self::Author => "Author",
            Self::Narrator => "Narrator",
            Self::Series => "Series",
            Self::Decade => "Decade",
            Self::WatchStatus => "WatchStatus",
            Self::ContentRating => "ContentRating",
            Self::Resolution => "Resolution",
            Self::DynamicRange => "DynamicRange",
            Self::Studio => "Studio",
            Self::Network => "Network",
            Self::Country => "Country",
            Self::AudioLanguage => "AudioLanguage",
            Self::SubtitleLanguage => "SubtitleLanguage",
            Self::OriginalLanguage => "OriginalLanguage",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::WatchStatus => "Watch Status",
            Self::ContentRating => "Content Rating",
            Self::DynamicRange => "Dynamic Range",
            Self::AudioLanguage => "Audio Language",
            Self::SubtitleLanguage => "Subtitle Language",
            Self::OriginalLanguage => "Original Language",
            other => other.name(),
        }
    }

    /// Its values. `offered`: what the server says there is; without it only the fixed ones are known.
    pub fn choices(self, offered: Option<&Facets>) -> Vec<Choice> {
        let fixed = |choices: &[(&str, &str)]| {
            let choices = choices.iter();
            choices
                .map(|(value, label)| (value.to_string(), label.to_string()))
                .collect()
        };
        let of = |values: fn(&Facets) -> &Vec<String>| {
            let values = offered.map(values).into_iter().flatten();
            values.map(|value| (value.clone(), value.clone())).collect()
        };
        match self {
            Self::Decade => (196..=202)
                .rev()
                .map(|decade| (format!("{decade}0"), format!("{decade}0s")))
                .collect(),
            Self::DynamicRange => fixed(&[("hdr", "HDR"), ("dolby_vision", "Dolby Vision")]),
            Self::WatchStatus => fixed(&[
                ("unwatched", "Unwatched"),
                ("in_progress", "In Progress"),
                ("watched", "Watched"),
                ("favorited", "Favorited"),
                ("watchlist", "Watchlist"),
            ]),
            Self::Genre => of(|facets| &facets.genres),
            Self::Author => of(|facets| &facets.authors),
            Self::Narrator => of(|facets| &facets.narrators),
            Self::Series => of(|facets| &facets.series),
            Self::ContentRating => of(|facets| &facets.content_ratings),
            Self::Resolution => of(|facets| &facets.resolutions),
            Self::Studio => of(|facets| &facets.studios),
            Self::Network => of(|facets| &facets.networks),
            Self::Country => of(|facets| &facets.countries),
            Self::AudioLanguage => of(|facets| &facets.audio_languages),
            Self::SubtitleLanguage => of(|facets| &facets.subtitle_languages),
            Self::OriginalLanguage => of(|facets| &facets.original_languages),
        }
    }

    pub fn chosen(self, filter: &Filter) -> &[String] {
        filter.facets.get(self.name()).map_or(&[], Vec::as_slice)
    }

    /// Chooses a value, or takes it back. A title has one watch status, so another one replaces it.
    pub fn toggle(self, filter: &mut Filter, value: &str) {
        let values = filter.facets.entry(self.name().to_owned()).or_default();
        match values.iter().position(|chosen| chosen == value) {
            Some(at) => {
                values.remove(at);
            }
            None => {
                if self == Self::WatchStatus {
                    values.clear();
                }
                values.push(value.to_owned());
                values.sort_by(|a, b| ordinal_cmp(Some(a), Some(b)));
            }
        }
        if values.is_empty() {
            self.clear(filter);
        }
    }

    pub fn clear(self, filter: &mut Filter) {
        filter.facets.remove(self.name());
    }
}

/// How many facets have a value.
pub fn active_facets(filter: &Filter) -> usize {
    let facets = filter.facets.values();
    facets.filter(|values| !values.is_empty()).count()
}

/// Clear filters would change something, if only "Any selected filter".
pub fn can_clear(filter: &Filter) -> bool {
    active_facets(filter) > 0 || !filter.match_all
}

/// The filter with another one's facets.
pub fn with_facets_of(filter: &Filter, facets: &Filter) -> Filter {
    Filter {
        sort: filter.sort.clone(),
        descending: filter.descending,
        ..facets.clone()
    }
}

pub fn without_facets(filter: &Filter) -> Filter {
    with_facets_of(filter, &sorted(""))
}

/// The kept JSON of a library's choices, as [`Filter`] writes it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    sort: Option<String>,
    descending: bool,
    match_all: bool,
    facets: std::collections::BTreeMap<String, Vec<Option<String>>>,
}

/// A library's kept choices. None when there are none that can be read. A field this client doesn't know becomes Date
/// Added, one that the library doesn't offer stays in use, and facets it doesn't offer are left out.
pub fn kept(json: Option<&str>, media_type: Option<&str>) -> Option<Filter> {
    let kept: Kept = serde_json::from_str(json?).ok()?;
    let field = catalog_browse::from_wire(kept.sort.as_deref());
    let mut filter = Filter {
        sort: field.map_or(by_date_added().sort, |field| FIELDS[field].wire.to_owned()),
        descending: kept.descending,
        match_all: kept.match_all,
        facets: Default::default(),
    };
    for facet in Facet::of_type(media_type) {
        let values = kept.facets.get(facet.name()).into_iter().flatten();
        for value in values.flatten().filter(|value| !value.is_empty()) {
            if !facet.chosen(&filter).contains(value) {
                facet.toggle(&mut filter, value);
            }
        }
    }
    Some(filter)
}

#[cfg(test)]
mod tests;
