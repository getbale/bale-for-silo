//! The way back from Who's watching: the profile that was closed for it can be opened again once, without its PIN, as long
//! as nobody else has signed in or been chosen.

use super::{SignIn, State, Viewer};
use crate::account_calls::profiles;
use crate::api::{Api, ApiError};

pub(super) struct ClosedProfile {
    pub profile: String,
    pub proof: Option<String>,
    /// Who acts since it was closed.
    since: Viewer,
    /// The server is asked once only.
    was_tried: bool,
    is_verified: bool,
}

impl State {
    pub(super) fn can_reopen(&self, since: Viewer) -> bool {
        self.is_signed_in()
            && self.profile.is_none()
            && self.viewer() == since
            && (self.closed.as_ref()).is_some_and(|closed| closed.since == since)
    }

    /// What is closed, while it can be opened again.
    fn reopenable(&mut self, since: Viewer) -> Option<&mut ClosedProfile> {
        self.can_reopen(since).then_some(self.closed.as_mut())?
    }
}

impl SignIn {
    /// Closes the profile and keeps its proof in memory for one way back. None: there is none.
    pub fn close_profile(&self) -> Option<(Viewer, String)> {
        self.memory.settings.forget();
        self.change(|state| {
            let (profile, proof) = (state.profile.take(), state.proof.take());
            state.select(None, None);
            let profile = profile.filter(|profile| !profile.is_empty())?;
            if !state.is_signed_in() {
                return None;
            }
            let since = state.viewer();
            state.closed = Some(ClosedProfile {
                profile: profile.clone(),
                proof,
                since,
                was_tried: false,
                is_verified: false,
            });
            Some((since, profile))
        })
    }

    /// Starts the one question to the server whether the profile may still be opened.
    pub(crate) fn try_closed(&self, since: Viewer) -> bool {
        let mut state = self.state();
        let closed = state.reopenable(since);
        closed.is_some_and(|closed| !std::mem::replace(&mut closed.was_tried, true))
    }

    /// The server's answer to [`Self::try_closed`].
    pub(crate) fn has_verified(&self, since: Viewer) -> bool {
        let mut state = self.state();
        let closed = state.reopenable(since);
        closed.is_some_and(|closed| {
            closed.is_verified = true;
            true
        })
    }

    /// Opens it again. False when it was not verified, or somebody else was chosen since.
    pub fn reopen(&self, since: Viewer) -> bool {
        let can_reopen = {
            let mut state = self.state();
            state
                .reopenable(since)
                .is_some_and(|closed| closed.is_verified)
        };
        if can_reopen {
            self.memory.settings.forget();
        }
        can_reopen
            && self.change(|state| {
                let Some(closed) = state.closed.take_if(|closed| closed.since == since) else {
                    return false;
                };
                state.select(Some(closed.profile), closed.proof);
                true
            })
    }
}

/// Asks for something that only the profile itself may see. The list of the account's profiles would not do: it doesn't look
/// at the profile that asks, so a deleted one or an old proof would pass.
pub(crate) fn may_be_opened(api: Api) -> Result<bool, ApiError> {
    Ok(profiles::libraries(api)?.is_some())
}
