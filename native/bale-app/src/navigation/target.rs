//! The pages that Bale goes to, and what each starts with.

use std::borrow::Cow;

use crate::grid_page::source::Source;
use crate::host::Start;
use crate::shell::root::Root;
use crate::sign_in_page::{Opens, Sample};
use crate::{
    calendar_page, grid_page, landing_page, person_page, profile_editor_page, profile_picture_page,
    profiles_page, request_title_page, requests_page, shell, sign_in_page, title_page,
};

/// Only the debug server opens pages with made-up content: in a viewer's build every `is_sample` is false.
const HAS_SAMPLES: bool = cfg!(any(test, feature = "debug-probes"));

/// A page of a title. An episode's and a season's page shows their series.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Title {
    pub id: String,
    /// Its type, when what opens the page knows it: the page then loads in its type's shape.
    pub kind: Option<String>,
    /// The season a series opens on, and the episode of it.
    pub season: Option<i64>,
    pub episode: Option<String>,
    /// None: it is opened from a list of no one library.
    pub library: Option<String>,
    /// It is opened from the similar titles of the page below it.
    pub is_similar: bool,
}

/// Where to go.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// The bar, with the page under it that it asks for by itself.
    Shell,
    /// `keeps_choices`: a library's Browse keeps its Sort and Filter on this Xbox.
    Grid {
        source: Source,
        keeps_choices: bool,
    },
    Person {
        id: String,
    },
    Search,
    /// Search with made-up results (debug server).
    #[cfg(any(test, feature = "debug-probes"))]
    SearchSample(crate::search_page::Sample),
    Calendar,
    Home,
    Recommended {
        library_id: String,
        title: String,
        media_scope: Option<String>,
    },
    ForYou,
    /// `is_sample`: with built-in rows, of which nothing is sent (debug server).
    Requests {
        is_sample: bool,
    },
    RequestTitle {
        media_type: String,
        tmdb_id: i64,
    },
    Title(Title),
    /// Who's watching.
    Profiles {
        /// The viewer chose to add a profile: that comes first.
        adds: bool,
        /// The profile that a switch has just closed: focus starts on it.
        opened: Option<String>,
        /// Made-up profiles (debug server).
        is_sample: bool,
        opens_pad: bool,
    },
    /// None: a new profile.
    ProfileEditor {
        profile: Option<String>,
        is_sample: bool,
    },
    ProfilePicture {
        /// The profile whose form was never on screen (debug server).
        profile: Option<String>,
        is_sample: bool,
    },
    Settings,
    HomeSections,
    /// Settings › Accounts. `is_sample`: with made-up servers and accounts, like the next two (debug server).
    Accounts {
        is_sample: bool,
    },
    ChangeAccount {
        is_sample: bool,
    },
    SignIn {
        opens: Opens,
        /// An account was just chosen on Change account: once it is open, its picker waits for a choice.
        chooses: bool,
        sample: Option<Sample>,
    },
}

/// What a page starts with that no page before it knows: the host's, and the session's
/// ([`crate::in_session::household::start`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The choices that a library or the Calendar kept.
    pub filter: Option<String>,
    /// Whether the library keeps its choices.
    pub preserve: bool,
    /// The viewer's language, then what it falls back to.
    pub languages: Vec<String>,
    /// Whose requests: the session counts the viewers.
    pub requests_viewer: u64,
    /// What the shell calls the viewer and the server.
    pub name: String,
    pub server: String,
    /// The address of the profile's picture.
    pub picture: Option<String>,
}

/// Which facts of a new page this Xbox keeps or knows itself ([`crate::in_session::kept::facts`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Needs {
    Library {
        library_id: String,
        media_type: Option<String>,
    },
    Calendar,
}

impl Target {
    /// A page under the shell's bar.
    pub fn of_root(root: Root) -> Self {
        match root {
            Root::Home => Self::Home,
            Root::Recommended {
                library_id,
                title,
                media_scope,
            } => Self::Recommended {
                library_id,
                title,
                media_scope: media_scope.map(str::to_owned),
            },
            Root::Grid { source } => Self::Grid {
                keeps_choices: matches!(source, Source::Library { .. }),
                source,
            },
            Root::ForYou => Self::ForYou,
            Root::Calendar => Self::Calendar,
            Root::Search => Self::Search,
            #[cfg(any(test, feature = "debug-probes"))]
            Root::SearchSample(sample) => Self::SearchSample(sample),
            Root::Requests => Self::Requests { is_sample: false },
            #[cfg(any(test, feature = "debug-probes"))]
            Root::RequestsSample => Self::Requests { is_sample: true },
        }
    }

    pub fn who_is_watching(adds: bool, opened: Option<String>) -> Self {
        Self::Profiles {
            adds,
            opened,
            is_sample: false,
            opens_pad: false,
        }
    }

    pub fn sign_in(opens: Opens, chooses: bool) -> Self {
        Self::SignIn {
            opens,
            chooses,
            sample: None,
        }
    }

    pub fn needs(&self) -> Option<Needs> {
        Some(match self {
            Self::Grid {
                source:
                    Source::Library {
                        library_id,
                        media_type,
                        ..
                    },
                keeps_choices: true,
            } => Needs::Library {
                library_id: library_id.clone(),
                media_type: media_type.clone(),
            },
            Self::Calendar => Needs::Calendar,
            _ => return None,
        })
    }

    /// What the page starts with. `profile`: the one that is open.
    pub fn start(&self, profile: Option<&str>, facts: Facts) -> Start {
        let profile = profile.map(str::to_owned);
        match self.clone() {
            Self::Shell => Start::Shell(shell::Start {
                profile,
                name: facts.name,
                server: facts.server,
                picture: facts.picture,
            }),
            Self::Grid { source, .. } => Start::Grid(grid_page::Start {
                source,
                viewer: profile.unwrap_or_default(),
                filter: facts.filter,
                preserve: facts.preserve,
            }),
            Self::Person { id } => Start::Person(person_page::Start { person_id: id }),
            Self::Search => Start::Search,
            #[cfg(any(test, feature = "debug-probes"))]
            Self::SearchSample(sample) => Start::SearchSample(sample),
            Self::Calendar => Start::Calendar(calendar_page::Start {
                filter: facts.filter,
                languages: facts.languages,
            }),
            Self::Home => Start::Landing(landing_page::Feed::Home {
                profile: profile.filter(|profile| !profile.is_empty()),
            }),
            Self::Recommended {
                library_id,
                title,
                media_scope,
            } => Start::Landing(landing_page::Feed::Library {
                library_id,
                media_scope,
                title,
            }),
            Self::ForYou => Start::Landing(landing_page::Feed::ForYou),
            Self::Requests { is_sample } => Start::Requests(requests_page::Start {
                viewer: facts.requests_viewer,
                is_sample,
            }),
            Self::RequestTitle {
                media_type,
                tmdb_id,
            } => Start::RequestTitle(request_title_page::Start {
                viewer: facts.requests_viewer,
                media_type,
                tmdb_id,
            }),
            Self::Title(title) => Start::Title(title_page::Start {
                id: title.id,
                kind: title.kind,
                season: title.season,
                episode: title.episode,
                library: title.library,
            }),
            Self::Profiles {
                adds,
                is_sample,
                opens_pad,
                ..
            } => Start::Profiles(profiles_page::Start {
                adds,
                is_sample,
                opens_pad,
            }),
            Self::ProfileEditor { profile, is_sample } => {
                Start::ProfileEditor(profile_editor_page::Start { profile, is_sample })
            }
            Self::ProfilePicture { profile, is_sample } => {
                Start::ProfilePicture(profile_picture_page::Start { profile, is_sample })
            }
            Self::Settings => Start::Settings,
            Self::HomeSections => Start::HomeSections,
            Self::Accounts { .. } => Start::Accounts,
            Self::ChangeAccount { .. } => Start::ChangeAccount,
            Self::SignIn { opens, sample, .. } => {
                Start::SignIn(sign_in_page::Start { opens, sample })
            }
        }
    }

    /// The page says when it takes the focus, and on what ([`Request::FocusPage`](crate::host::Request::FocusPage)); the
    /// others take it as they open.
    pub fn places_focus(&self) -> bool {
        match self {
            Self::Search | Self::Calendar => true,
            #[cfg(any(test, feature = "debug-probes"))]
            Self::SearchSample(_) => true,
            _ => self.has_own_bar(),
        }
    }

    /// The page is never under the shell's bar. Who's watching, a profile's form and its pictures are the account's,
    /// whichever profile is open; Change account and sign-in are nobody's.
    pub fn has_own_bar(&self) -> bool {
        self.is_of_the_household()
            || matches!(self, Self::ChangeAccount { .. } | Self::SignIn { .. })
    }

    fn is_of_the_household(&self) -> bool {
        matches!(
            self,
            Self::Profiles { .. } | Self::ProfileEditor { .. } | Self::ProfilePicture { .. }
        )
    }

    /// Whoever is signed in can change under it.
    pub fn is_nobodys(&self) -> bool {
        matches!(
            self,
            Self::Accounts { .. } | Self::ChangeAccount { .. } | Self::SignIn { .. }
        )
    }

    /// It comes on screen at once: while it faded in, the page it covers would show through it.
    pub fn covers_at_once(&self) -> bool {
        matches!(self, Self::Settings)
    }

    /// The page reads the settings that its cards' art follows itself.
    pub fn reads_art(&self) -> bool {
        matches!(
            self,
            Self::Home | Self::Calendar | Self::Title(_) | Self::HomeSections
        )
    }

    /// The accent's gradient is behind the page. A title's own backdrop is all there is behind it.
    pub fn has_gradient(&self) -> bool {
        !matches!(self, Self::Title(_) | Self::Shell)
    }

    /// Its profiles are made up.
    pub fn is_sample_household(&self) -> bool {
        HAS_SAMPLES
            && matches!(
                self,
                Self::Profiles {
                    is_sample: true,
                    ..
                } | Self::ProfileEditor {
                    is_sample: true,
                    ..
                } | Self::ProfilePicture {
                    is_sample: true,
                    ..
                }
            )
    }

    /// Its servers and accounts are made up.
    pub fn is_sample_connection(&self) -> bool {
        HAS_SAMPLES
            && matches!(
                self,
                Self::Accounts { is_sample: true }
                    | Self::ChangeAccount { is_sample: true }
                    | Self::SignIn {
                        sample: Some(_),
                        ..
                    }
            )
    }

    pub fn is_sample(&self) -> bool {
        self.is_sample_household() || self.is_sample_connection()
    }

    /// Which page, for the debug server.
    pub fn kind(&self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Shell => "shell",
            Self::Grid { .. } => "grid",
            Self::Person { .. } => "person",
            Self::Search => "search",
            #[cfg(any(test, feature = "debug-probes"))]
            Self::SearchSample(_) => "search-sample",
            Self::Calendar => "calendar",
            Self::Home => "home",
            Self::Recommended { .. } => "recommended",
            Self::ForYou => "foryou",
            #[cfg(any(test, feature = "debug-probes"))]
            Self::Requests { is_sample: true } => "requests-sample",
            Self::Requests { .. } => "requests",
            Self::RequestTitle {
                media_type,
                tmdb_id,
            } => return format!("request-title type={media_type} tmdb={tmdb_id}").into(),
            Self::Title(_) => "title",
            Self::Profiles { .. } => "profiles",
            Self::ProfileEditor { .. } => "profile-editor",
            Self::ProfilePicture { .. } => "profile-picture",
            Self::Settings => "settings",
            Self::HomeSections => "home-sections",
            Self::Accounts { .. } => "accounts",
            Self::ChangeAccount { .. } => "change-account",
            Self::SignIn { .. } => "sign-in",
        })
    }
}
