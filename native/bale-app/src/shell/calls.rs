//! What the shell reads, and what it keeps on this Xbox.

use std::collections::HashMap;

use bale_core::account_calls::profiles;
use bale_core::api::{Api, ApiError};
use bale_core::app_session;
use bale_core::app_storage::profile::{self, LibraryTab as KeptTab};
use bale_core::app_storage::{self, StoreError, Stores};
use bale_core::grid_calls::library_shelves;
use bale_core::household::Members;
use bale_core::request_calls::{self, ViewerArguments};
use bale_core::saved_servers::SavedAccount;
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
    Requests(bool),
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
            Self::KeepLibrary { .. } => "shell.keep_library",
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
                Answer::Requests(status.is_enabled())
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

    /// The bar has its tabs also when the viewer opened a title before they were there. A choice is kept wherever the viewer
    /// goes next.
    fn outlives_the_visit(&self) -> bool {
        matches!(
            self,
            Self::Libraries { .. } | Self::Profiles | Self::KeepLibrary { .. }
        )
    }

    fn ends_with_the_page(&self) -> bool {
        matches!(self, Self::Libraries { .. } | Self::Profiles)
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
