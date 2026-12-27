//! The pages that the shell shows under its bar, and those that open over the shell.

use bale_core::grid_calls::PersonalList;
use serde::{Deserialize, Serialize};

use super::library_menu::Section;
use super::tabs::{Library, LibraryTab};
use crate::grid_page::source::Source;

/// The page under the bar.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "root", rename_all = "snake_case")]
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
    Requests,
    /// Requests with built-in rows, of which nothing is sent (debug server).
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
            Self::Requests => "requests",
            Self::RequestsSample => "requests-sample",
        }
    }

    /// It was opened from the avatar.
    pub fn is_requests(&self) -> bool {
        matches!(self, Self::Requests | Self::RequestsSample)
    }
}

/// A page that covers the shell. The shell comes back when the viewer leaves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "over", rename_all = "snake_case")]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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
