//! Whom a request is for.

use serde::{Deserialize, Serialize};

use super::{SignIn, State};

/// One account with one selected profile. A request made for it is not sent, and its answer doesn't count, once another
/// account or profile acts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Viewer {
    pub(super) account: u64,
    pub(super) selection: u64,
}

impl Viewer {
    /// Counts the viewers of a login: a later one has a higher number.
    pub fn number(self) -> u64 {
        self.account + self.selection
    }
}

/// The profile that a request names.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActingAs {
    /// Whichever profile acts when it is sent.
    #[default]
    Current,
    /// Only this viewer.
    Viewer(Viewer),
    /// None, but with the proof of the acting profile: for the list of the account's profiles.
    Household,
    /// The profile that was closed for this selection (sign_in/switched.rs).
    Closed(Viewer),
}

impl State {
    pub(super) fn viewer(&self) -> Viewer {
        Viewer {
            account: self.account_number,
            selection: self.selection,
        }
    }

    pub(super) fn is_current(&self, acting: &ActingAs) -> bool {
        match acting {
            ActingAs::Current | ActingAs::Household => true,
            ActingAs::Viewer(viewer) => {
                *viewer == self.viewer() && self.is_signed_in() && self.profile.is_some()
            }
            ActingAs::Closed(viewer) => self.can_reopen(*viewer),
        }
    }
}

impl SignIn {
    /// Selects the profile that browsing and playback act as; None: nobody has chosen.
    pub fn use_profile(&self, profile: Option<String>, proof: Option<String>) {
        self.memory.forget_viewer();
        self.change(|state| state.select(profile, proof));
    }
}

impl State {
    pub(super) fn select(&mut self, profile: Option<String>, proof: Option<String>) {
        self.selection += 1;
        self.profile = profile;
        self.proof = proof;
    }
}
