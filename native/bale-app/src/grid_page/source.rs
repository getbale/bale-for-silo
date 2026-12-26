//! What a grid page shows: where its cards come from, its title and its words.

use bale_core::api::ApiError;
use bale_core::catalog::card::Card;
use bale_core::dotnet::trim_lower;
use bale_core::grid_calls::{self, Browse, Cards, PersonalList};
use bale_core::page_calls::Widths;
use serde::{Deserialize, Serialize};

use super::filter;

/// A page as the host names it, and as a page names the next one to the host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// HistoryViewModel.kt: the titles watched, the last one first.
    History {},
    /// A row's Explore all (SectionBrowseArgs).
    Section {
        section_id: String,
        title: String,
        /// The library page the row is on; none on Home.
        library_id: Option<String>,
        media_scope: Option<String>,
        /// A row of Home can be about one library too: its titles open in that one.
        opens_in: Option<String>,
    },
    /// A library's Browse.
    Library {
        library_id: String,
        title: String,
        media_type: Option<String>,
    },
    /// A library's Collections, a shelf for each group of them.
    Collections {
        library_id: String,
        title: String,
        media_scope: Option<String>,
    },
    Collection {
        id: String,
        title: String,
        user_collection: bool,
        /// Where it was opened. Its titles can live in other libraries too.
        library_id: Option<String>,
        media_scope: Option<String>,
        /// The type of its library, which picks the choices of Sort and Filter when there is no scope
        /// (TvAppNavigation.kt onOpenCollection). None: those of all videos.
        #[serde(default)]
        library_type: Option<String>,
    },
    /// The watchlist or the favorites.
    Personal {
        list: PersonalList,
        /// On For You, where Favorites shows films or series.
        #[serde(default)]
        inline: bool,
        /// Shown because there are no recommendations yet.
        #[serde(default)]
        fallback: bool,
    },
}

/// An empty page's words, tvOS's (Localizable.xcstrings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Empty {
    pub heading: &'static str,
    pub hint: &'static str,
    /// Filters hid every title: the page offers to clear them.
    pub clear_filters: bool,
}

const fn empty(heading: &'static str, hint: &'static str) -> Empty {
    Empty {
        heading,
        hint,
        clear_filters: false,
    }
}

/// rowPage.unavailable: the server has no such row any more.
pub const UNAVAILABLE: Empty = empty("Row unavailable", "This row is no longer available.");
const NO_MATCHES: Empty = empty("No titles match your filters", "");
const FAVORITES_HINT: &str = "Add favorites from any detail page and they will appear here.";

impl Source {
    pub fn title(&self) -> &str {
        match self {
            Self::History {} => "Watch History",
            Self::Personal { list, .. } => match list {
                PersonalList::Watchlist => "Watchlist",
                PersonalList::Favorites => "Favorites",
            },
            Self::Section { title, .. }
            | Self::Library { title, .. }
            | Self::Collections { title, .. }
            | Self::Collection { title, .. } => title,
        }
    }

    /// The library its titles open in; None for a list of no one library.
    pub fn opens_in(&self) -> Option<&str> {
        match self {
            Self::History {} | Self::Personal { .. } => None,
            Self::Section { opens_in, .. } => opens_in.as_deref(),
            Self::Library { library_id, .. } | Self::Collections { library_id, .. } => {
                Some(library_id)
            }
            Self::Collection { library_id, .. } => library_id.as_deref(),
        }
    }

    /// The query its Sort and Filter change; None for a page without them.
    pub fn query(&self) -> Option<Browse> {
        let own_order = filter::keeping_order();
        Some(match self {
            Self::History {} | Self::Section { .. } | Self::Collections { .. } => return None,
            Self::Library {
                library_id,
                media_type,
                ..
            } => Browse {
                library_id: Some(library_id.clone()),
                media_type: media_type.clone(),
                ..of(filter::by_date_added())
            },
            Self::Collection {
                id,
                user_collection,
                library_id,
                media_scope,
                ..
            } => {
                // navigation/TvAppNavigation.kt: only films and series are asked for by type.
                let scope = media_scope
                    .as_deref()
                    .filter(|scope| ["movie", "series"].contains(scope));
                Browse {
                    library_id: scope.and(library_id.clone()),
                    media_type: scope.map(str::to_owned),
                    collection_id: Some(id.clone()),
                    user_collection: *user_collection,
                    ..of(own_order)
                }
            }
            Self::Personal { list, .. } => Browse {
                media_type: self.shows_kinds().then(|| "movie".to_owned()),
                personal_list: Some(*list),
                ..of(own_order)
            },
        })
    }

    /// Inline Favorites, with its Movies and TV Shows (TvPersonalScreens.kt TvFavoritesInline).
    pub fn shows_kinds(&self) -> bool {
        matches!(
            self,
            Self::Personal {
                list: PersonalList::Favorites,
                inline: true,
                ..
            }
        )
    }

    /// Whose choices Sort and Filter offer: "movie", "series", "audiobook", or None for those of all videos.
    pub fn controls_type(&self) -> Option<&str> {
        match self {
            Self::Library { media_type, .. } => media_type.as_deref(),
            Self::Collection {
                media_scope: Some(scope),
                ..
            } => Some(scope),
            Self::Collection { library_type, .. } => {
                match trim_lower(library_type.as_deref()).as_deref() {
                    Some("movie" | "movies" | "film") => Some("movie"),
                    Some("series" | "show" | "shows" | "tv") => Some("series"),
                    Some("audiobook" | "audiobooks") => Some("audiobook"),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Its list is read again on every visit, so that what changed on a title's page shows.
    pub fn is_reread_on_return(&self) -> bool {
        matches!(self, Self::History {} | Self::Personal { .. })
    }

    pub fn is_library(&self) -> bool {
        matches!(self, Self::Library { .. })
    }

    /// What reads its cards. `query`: the state of [`query`](Self::query).
    pub fn cards(&self, query: Option<&Browse>) -> Cards {
        const TV: Widths = Widths {
            poster: 208,
            backdrop: 1920,
            logo: 880,
            still: 372,
        };
        // Explore all shares Home's pictures; the other grids take their own size.
        const GRID: Widths = Widths { poster: 276, ..TV };
        let titles = |source, widths| Cards::Titles { source, widths };
        match (self, query) {
            (_, Some(query)) => titles(grid_calls::Source::Browse(query.clone()), GRID),
            (Self::Collections { library_id, .. }, None) => Cards::Collections {
                library_id: library_id.clone(),
            },
            (
                Self::Section {
                    section_id,
                    library_id,
                    media_scope,
                    ..
                },
                None,
            ) => titles(
                grid_calls::Source::Section {
                    section_id: section_id.clone(),
                    library_id: library_id.clone(),
                    media_scope: media_scope.clone(),
                },
                TV,
            ),
            (_, None) => titles(grid_calls::Source::History {}, GRID),
        }
    }

    /// The page a card of a collection opens.
    pub fn collection(&self, card: &Card) -> Option<Self> {
        let target = card.collection.as_ref()?;
        // From a library's Collections it stays in that library and its scope.
        let (library_id, media_scope) = match self {
            Self::Collections {
                library_id,
                media_scope,
                ..
            } => (Some(library_id.clone()), media_scope.clone()),
            _ => (target.library_id.clone(), None),
        };
        Some(Self::Collection {
            id: target.id.clone(),
            title: card.title.clone(),
            user_collection: target.user_collection,
            library_id,
            media_scope,
            library_type: None,
        })
    }

    /// The words of the empty page. `query` as in [`cards`](Self::cards); `has_items`: whether the library has titles that
    /// the filter hides, if the server said so.
    pub fn empty(&self, query: Option<&Browse>, has_items: Option<bool>) -> Empty {
        let is_filtered = query.is_some_and(|query| query.filter.has_facets());
        let kind = query.and_then(|query| query.media_type.as_deref());
        match self {
            Self::Collection { .. } | Self::Personal { .. } if is_filtered => NO_MATCHES,
            Self::History {} => empty("No watch history", "Items you watch will appear here"),
            Self::Section { .. } => empty(
                "Nothing here yet",
                "This row does not have any items right now.",
            ),
            Self::Collections { .. } => empty(
                "No collections yet",
                "Collections created on the server will appear here.",
            ),
            Self::Collection { .. } => empty(
                "Collection is empty",
                "This collection does not have any items yet.",
            ),
            // BrowseEmptyReason.swift: an empty library is not one whose filters hide everything.
            Self::Library { .. } if has_items == Some(false) => empty(
                "This library is empty",
                "There is nothing in this library yet.",
            ),
            Self::Library { .. } => Empty {
                clear_filters: true,
                ..NO_MATCHES
            },
            Self::Personal { list, .. } => match (list, kind) {
                (PersonalList::Watchlist, _) => empty(
                    "Watchlist is empty",
                    "Tap the bookmark icon on any item to add it here",
                ),
                (_, Some("movie")) => empty("No favorite movies", FAVORITES_HINT),
                (_, Some("series")) => empty("No favorite TV shows", FAVORITES_HINT),
                _ => empty(
                    "No favorites",
                    "Tap the heart icon on any item to add it here",
                ),
            },
        }
    }

    /// What the page says when its first page can't be read, and whether the server's own words come before it.
    pub fn failure(&self) -> (&'static str, bool) {
        match self {
            Self::History {} => ("Couldn't load watch history.", false),
            Self::Personal {
                list: PersonalList::Watchlist,
                ..
            } => ("Couldn't load your watchlist.", false),
            Self::Personal { .. } => ("Couldn't load your favorites.", false),
            Self::Collection { .. } => ("Failed to load collection", false),
            Self::Section { .. } => ("Couldn't load this row.", false),
            Self::Collections { .. } => ("Failed to load collections", true),
            Self::Library { .. } => ("Failed to load library", true),
        }
    }

    /// The server has no such list any more, which only Explore all tells from other failures.
    pub fn is_gone(&self, error: &ApiError) -> bool {
        let is_missing = matches!(error, ApiError::Refused(refusal) if refusal.status == 404);
        is_missing && matches!(self, Self::Section { .. })
    }

    /// Whether the title line stays over the error: the saved lists keep their controls reachable.
    pub fn keeps_header_with_error(&self) -> bool {
        matches!(self, Self::Personal { .. } | Self::Collections { .. })
    }
}

fn of(filter: grid_calls::Filter) -> Browse {
    Browse {
        library_id: None,
        media_type: None,
        collection_id: None,
        user_collection: false,
        personal_list: None,
        name_prefix: None,
        filter,
    }
}

#[cfg(test)]
mod tests;
