//! The pages that the shell shows under its bar, and those that open over the shell.

use bale_core::grid_calls::PersonalList;

use super::library_menu::Section;
use super::tabs::{Library, LibraryTab};
use crate::grid_page::source::Source;

/// The page under the bar.
#[derive(Clone, Debug, PartialEq)]
pub enum Root {
    Home,
    /// A library's Recommended.
    Recommended {
        library_id: String,
        title: String,
        media_scope: Option<&'static str>,
    },
    /// A library's Browse or Collections, or one of For You's saved lists.
    Grid {
        source: Source,
    },
    ForYou,
    Calendar,
    Search,
    /// Search with made-up results, of which nothing opens (debug server).
    #[cfg(any(test, feature = "debug-probes"))]
    SearchSample(crate::search_page::Sample),
    Requests,
    /// Requests with built-in rows, of which nothing is sent (debug server).
    #[cfg(any(test, feature = "debug-probes"))]
    RequestsSample,
}

impl Root {
    /// A section of a library, as a tab of this type shows it.
    pub fn of_library(tab: &LibraryTab, library: &Library, section: Section) -> Self {
        let library_id = library.id.clone();
        let title = tab.name_of(library).to_owned();
        let scope = tab.kind.media_scope();
        let source = match section {
            Section::Recommended => {
                return Self::Recommended {
                    library_id,
                    title,
                    media_scope: scope,
                };
            }
            Section::Browse => Source::Library {
                library_id,
                title,
                media_type: scope.map(str::to_owned),
            },
            Section::Collections => Source::Collections {
                library_id,
                title,
                media_scope: scope.map(str::to_owned),
            },
        };
        Self::Grid { source }
    }

    /// One of For You's saved lists. `fallback`: there is nothing to recommend, and it stands in.
    pub fn saved_list(list: PersonalList, fallback: bool) -> Self {
        let source = Source::Personal {
            list,
            inline: true,
            fallback,
        };
        Self::Grid { source }
    }

    /// It shows this saved list already, whether or not it stands in for another page.
    pub fn is_saved_list(&self, wanted: PersonalList) -> bool {
        matches!(self, Self::Grid { source: Source::Personal { list, inline: true, .. } } if *list == wanted)
    }

    /// A page of rows with its own way back to the bar.
    pub fn is_landing(&self) -> bool {
        matches!(self, Self::Home | Self::Recommended { .. } | Self::ForYou)
    }

    /// For the debug server.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Recommended { .. } => "recommended",
            Self::Grid { .. } => "grid",
            Self::ForYou => "foryou",
            Self::Calendar => "calendar",
            Self::Search => "search",
            #[cfg(any(test, feature = "debug-probes"))]
            Self::SearchSample(_) => "search-sample",
            Self::Requests => "requests",
            #[cfg(any(test, feature = "debug-probes"))]
            Self::RequestsSample => "requests-sample",
        }
    }

    pub fn is_search(&self) -> bool {
        match self {
            Self::Search => true,
            #[cfg(any(test, feature = "debug-probes"))]
            Self::SearchSample(_) => true,
            _ => false,
        }
    }

    /// It was opened from the avatar.
    pub fn is_requests(&self) -> bool {
        match self {
            Self::Requests => true,
            #[cfg(any(test, feature = "debug-probes"))]
            Self::RequestsSample => true,
            _ => false,
        }
    }
}

/// A page that covers the shell. The shell comes back when the viewer leaves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    History,
    Settings,
    ChangeAccount,
    /// Who's watching, to choose another profile. `adds`: with the form for a new one.
    Profiles {
        adds: bool,
    },
}

/// How focus comes to the page under the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// The viewer comes down to it.
    Down,
    /// Where it was.
    Restore,
    /// The page was picked again: it starts anew.
    Again,
    /// The same, for a saved list that stands in for For You.
    AgainAsFallback,
}
