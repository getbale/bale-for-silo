//! What the shell reads, and what it keeps on this Xbox.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

use bale_core::account_calls::profiles;
use bale_core::api::{Api, ApiError};
use bale_core::app_session;
use bale_core::app_storage::profile::{self, LibraryTab as KeptTab};
use bale_core::app_storage::{self, StoreError, Stores, server};
use bale_core::grid_calls::library_shelves;
use bale_core::household::Members;
use bale_core::request_calls::{self, Status, ViewerArguments};
use bale_core::saved_servers::{SavedAccount, to_base_url};
use bale_core::server_probe;
use bale_core::session_memory::Memory;

use super::tabs::{LibraryTab, LibraryType, library_tabs};
use crate::page;

/// The library that each tab shows, for those where the viewer chose one.
pub type Chosen = HashMap<LibraryType, String>;

/// The question what the viewer may request takes the place of the one before it.
pub const REQUESTS: u8 = 1;

#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// The libraries that the profile can see.
    Libraries { profile: Option<String> },
    /// Whether this library has collections.
    HasCollections { library: String },
    /// The account's profiles.
    Profiles,
    /// Whether the server takes requests from the viewer. `viewer`: as the host counts them.
    Requests { viewer: u64 },
    /// The badges on cards, for every page of the session ([`Request::LookRead`](crate::host::Request::LookRead)).
    Badges { has_profile: bool },
    /// Whose ratings the server shows, as [`Self::Badges`].
    Ratings,
    /// The server's own colour, which counts from the next start on. Asked once: later it is kept with the server's name.
    ServerAccent,
    /// Keep the library that a tab shows.
    KeepLibrary {
        profile: Option<String>,
        tab: LibraryType,
        library: String,
    },
}

pub enum Answer {
    Libraries {
        tabs: Vec<LibraryTab>,
        chosen: Chosen,
    },
    HasCollections(bool),
    Profiles(Members),
    Requests(Status),
    /// Their names; the session has them.
    Ratings(Vec<String>),
    /// The session has it.
    Look,
    Kept,
}

impl page::Call for Call {
    type Answer = Answer;

    fn name(&self) -> &'static str {
        match self {
            Self::Libraries { .. } => "shell.libraries",
            Self::HasCollections { .. } => "shell.collections",
            Self::Profiles => "shell.profiles",
            Self::Requests { .. } => "shell.requests",
            Self::Badges { .. } => "shell.badges",
            Self::Ratings => "shell.ratings",
            Self::ServerAccent => "shell.accent",
            Self::KeepLibrary { .. } => "shell.keep_library",
        }
    }

    /// Why the menu has no Requests, or a list no sort by a rating: the server's own words.
    fn report(&self, answer: &Answer) -> Option<String> {
        match answer {
            Answer::Requests(status) => {
                let enabled = status.is_enabled();
                Some(format!("enabled={enabled}, {}", status.summary()))
            }
            Answer::Ratings(names) if names.is_empty() => Some("none".to_owned()),
            Answer::Ratings(names) => Some(names.join(",")),
            _ => None,
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Answer, ApiError> {
        Ok(match self {
            Self::Libraries { profile } => {
                let tabs = library_tabs(profiles::libraries(api)?.unwrap_or_default());
                let chosen = with_account(|stores, account| {
                    chosen(stores, account, profile.as_deref(), &tabs)
                });
                Answer::Libraries {
                    tabs,
                    chosen: chosen.unwrap_or_default(),
                }
            }
            Self::HasCollections { library } => {
                Answer::HasCollections(!library_shelves(api, library)?.is_empty())
            }
            Self::Profiles => Answer::Profiles(memory.household.read(api)?),
            Self::Requests { viewer } => {
                let viewer = ViewerArguments { viewer: *viewer };
                let status = request_calls::status(api, &memory.requests, &viewer)?;
                Answer::Requests(status)
            }
            Self::Badges { has_profile } => {
                memory.look.read_badges(api, *has_profile)?;
                Answer::Look
            }
            Self::Ratings => Answer::Ratings(memory.look.read_ratings(api)?),
            Self::ServerAccent => {
                read_accent(api, app_storage::here())?;
                Answer::Kept
            }
            Self::KeepLibrary {
                profile,
                tab,
                library,
            } => {
                with_account(|stores, account| {
                    keep(stores, account, profile.as_deref(), *tab, library)
                });
                Answer::Kept
            }
        })
    }

    /// The bar has its tabs also when the viewer opened a title before they were there, and that title's page shows the
    /// badges. A choice is kept wherever the viewer goes next.
    fn outlives_the_visit(&self) -> bool {
        !matches!(self, Self::HasCollections { .. } | Self::Requests { .. })
    }

    fn ends_with_the_page(&self) -> bool {
        self.outlives_the_visit() && !matches!(self, Self::KeepLibrary { .. })
    }

    fn group(&self) -> Option<u8> {
        matches!(self, Self::Requests { .. }).then_some(REQUESTS)
    }
}

/// Reads or writes something of the open account. What this Xbox can't read or keep is as if it had never been chosen.
fn with_account<T>(
    work: impl FnOnce(&Stores, &SavedAccount) -> Result<T, StoreError>,
) -> Option<T> {
    let state = app_session::here()?.list.state();
    let account = app_session::saved_list::open_account(&state)?;
    work(app_storage::here(), account).ok()
}

/// A server that this Xbox signed in to before it asked for the colour is asked now, once in a run of Bale. What sign-in keeps
/// meanwhile is newer.
fn read_accent(api: Api, stores: &Stores) -> Result<(), ApiError> {
    static ASKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let server = to_base_url(api.server);
    let is_unknown = || matches!(server::accent(stores, &server), Ok(None));
    if !is_unknown() {
        return Ok(());
    }
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    let is_first = asked.get_or_insert_default().insert(server.clone());
    drop(asked);
    if !is_first {
        return Ok(());
    }
    // It tells everyone, so it hears nothing of who asks.
    let anyone = Api {
        headers: &Vec::new(),
        ..api
    };
    if let Some(branding) = server_probe::branding(anyone)?.filter(|_| is_unknown()) {
        // What this Xbox can't keep is asked again in the next run.
        _ = server::keep_accent(stores, &server, branding.accent_color.as_deref());
    }
    Ok(())
}

fn chosen(
    stores: &Stores,
    account: &SavedAccount,
    profile: Option<&str>,
    tabs: &[LibraryTab],
) -> Result<Chosen, StoreError> {
    // Only the account that was the installation's single session has the choices of an older version.
    let inherits = account
        .adopts_legacy_data
        .then_some(account.credential_key.as_str());
    let scope = account.server_scope();
    let mut chosen = Chosen::new();
    for tab in tabs {
        let kept = KeptTab {
            account_scope: &scope,
            profile,
            tab: tab.kind.title(),
        };
        if let Some(library) = profile::library_of_tab(stores, kept, inherits)? {
            chosen.insert(tab.kind, library);
        }
    }
    Ok(chosen)
}

fn keep(
    stores: &Stores,
    account: &SavedAccount,
    profile: Option<&str>,
    tab: LibraryType,
    library: &str,
) -> Result<(), StoreError> {
    let kept = KeptTab {
        account_scope: &account.server_scope(),
        profile,
        tab: tab.title(),
    };
    profile::keep_library_of_tab(stores, kept, library)
}

#[cfg(test)]
mod tests;
