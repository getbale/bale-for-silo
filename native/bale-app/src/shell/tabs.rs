//! The bar's tabs (ui-components.md B.4, behavior-spec TB-8). A library's tab stands for a type of library, not for one
//! library: it is there once the profile can see a library of its type (TvLibraryTabType.matches).

use bale_core::account_calls::profiles::UserLibrary;
use bale_core::dotnet::trim_lower;
use ui::icon::Icon;

use super::keys::TabKind;

/// In the order they stand in the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tab {
    Search,
    Home,
    Library(LibraryType),
    ForYou,
    Calendar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LibraryType {
    Movies,
    Series,
    Music,
    Audiobooks,
}

impl LibraryType {
    pub const ALL: [Self; 4] = [Self::Movies, Self::Series, Self::Music, Self::Audiobooks];

    /// The tab's title, and the name that the library it shows is kept under.
    pub fn title(self) -> &'static str {
        match self {
            Self::Movies => "Movies",
            Self::Series => "Series",
            Self::Music => "Music",
            Self::Audiobooks => "Audiobooks",
        }
    }

    /// What a page of a library with other things in it as well is narrowed to.
    pub fn media_scope(self) -> Option<&'static str> {
        match self {
            Self::Movies => Some("movie"),
            Self::Series => Some("series"),
            Self::Audiobooks => Some("audiobook"),
            Self::Music => None,
        }
    }

    /// A mixed library stands under Movies and under Series.
    fn has(self, kind: Option<&str>) -> bool {
        let kind = trim_lower(kind);
        let kind = kind.as_deref().unwrap_or_default();
        match self {
            Self::Movies => matches!(kind, "movie" | "movies" | "video" | "mixed"),
            Self::Series => matches!(kind, "series" | "show" | "shows" | "tv" | "mixed"),
            Self::Music => matches!(
                kind,
                "music" | "album" | "albums" | "artist" | "artists" | "audio"
            ),
            Self::Audiobooks => matches!(kind, "audiobook" | "audiobooks"),
        }
    }
}

impl Tab {
    pub fn title(self) -> &'static str {
        match self {
            Self::Search => "Search",
            Self::Home => "Home",
            Self::Library(library) => library.title(),
            Self::ForYou => "For You",
            Self::Calendar => "Calendar",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Search => Icon::Search,
            Self::Home => Icon::House,
            Self::Library(LibraryType::Movies) => Icon::Film,
            Self::Library(LibraryType::Series) => Icon::Tv,
            Self::Library(LibraryType::Music) => Icon::Music,
            Self::Library(LibraryType::Audiobooks) => Icon::BookHeadphones,
            Self::ForYou => Icon::Sparkles,
            Self::Calendar => Icon::Calendar,
        }
    }

    pub(super) fn kind(self) -> TabKind {
        match self {
            Self::Library(_) => TabKind::Library,
            Self::ForYou => TabKind::ForYou,
            Self::Search | Self::Home | Self::Calendar => TabKind::Plain,
        }
    }
}

/// A library that the profile can see.
#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub id: String,
    pub name: Option<String>,
    pub is_mixed: bool,
}

/// The libraries of a type, in the server's order; never none.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryTab {
    pub kind: LibraryType,
    pub libraries: Vec<Library>,
}

impl LibraryTab {
    /// What a library is called here; one without a name goes by its tab's.
    pub fn name_of<'a>(&self, library: &'a Library) -> &'a str {
        library.name.as_deref().unwrap_or(self.kind.title())
    }
}

/// The tab of each type that the profile has a library of.
pub fn library_tabs(libraries: Vec<UserLibrary>) -> Vec<LibraryTab> {
    let mut libraries = libraries;
    libraries.sort_by_key(|library| library.sort_order.unwrap_or(i64::MAX));
    let tab = |kind: LibraryType| {
        let own = libraries
            .iter()
            .filter(|library| kind.has(library.kind.as_deref()));
        let own = own.filter_map(|library| {
            Some(Library {
                id: library.id.clone()?,
                name: library.name.clone(),
                is_mixed: trim_lower(library.kind.as_deref()).as_deref() == Some("mixed"),
            })
        });
        LibraryTab {
            kind,
            libraries: own.collect(),
        }
    };
    let tabs = LibraryType::ALL.map(tab).into_iter();
    tabs.filter(|tab| !tab.libraries.is_empty()).collect()
}

/// The tabs in the bar. Audiobooks is there only when the viewer turned it on (Settings, General, Show Audiobooks), even
/// when there is a library of them (TvMediaDestinations.kt visibleTvRoots).
pub fn shown(libraries: &[LibraryTab], audiobooks: bool) -> Vec<Tab> {
    let libraries = libraries.iter().map(|tab| tab.kind);
    let libraries = libraries.filter(|kind| audiobooks || *kind != LibraryType::Audiobooks);
    let mut tabs = vec![Tab::Search, Tab::Home];
    tabs.extend(libraries.map(Tab::Library));
    tabs.extend([Tab::ForYou, Tab::Calendar]);
    tabs
}

#[cfg(test)]
mod tests;
