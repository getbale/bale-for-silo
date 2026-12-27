//! What cards and lists follow besides their own answers: the profile's badges, and whose ratings the server shows. The
//! shell reads both, and every page of the session looks here.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::api::{Api, ApiError};
use crate::card_overlay::{CardOverlayPreferencesData, FromResponsesArgs, from_responses};
use crate::rating_sources;
use crate::settings_calls::{CardOverlayArguments, card_overlays};

/// The badges aren't read again so soon, also when they couldn't be read.
const FRESH: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// None: not known yet.
    pub badges: Option<CardOverlayPreferencesData>,
    /// Empty until the first answer: a rating that the server may hide is never offered early.
    pub ratings: Vec<String>,
}

#[derive(Default)]
pub struct LookMemory(Mutex<State>);

#[derive(Default)]
struct State {
    look: Look,
    /// Counts the changes of `look`.
    version: u64,
    /// Counts the viewers: an answer for an earlier one counts for nothing.
    viewer: u64,
    badges: Reading,
}

#[derive(Default)]
enum Reading {
    #[default]
    Never,
    Now,
    EndedAt(Instant),
}

impl LookMemory {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is known, and its version: another one is another look.
    pub fn known(&self) -> (u64, Look) {
        let state = self.state();
        (state.version, state.look.clone())
    }

    pub fn version(&self) -> u64 {
        self.state().version
    }

    /// Another account or profile comes.
    pub fn forget(&self) {
        let mut state = self.state();
        state.viewer += 1;
        state.badges = Reading::Never;
        state.change(Look::default());
    }

    /// Reads the badges, unless they are being read or were just now. `has_profile`: someone watches, who may have chosen
    /// otherwise than the server. When it fails, what was known still counts, else Bale's own badges.
    pub fn read_badges(&self, api: Api, has_profile: bool) -> Result<(), ApiError> {
        let Some(viewer) = self.begin_badges() else {
            return Ok(());
        };
        let answer = card_overlays(api, &CardOverlayArguments { has_profile });
        let mut state = self.state();
        if state.viewer != viewer {
            return Ok(());
        }
        if matches!(answer, Err(ApiError::Stopped)) {
            state.badges = Reading::Never;
            return answer.map(drop);
        }
        state.badges = Reading::EndedAt(Instant::now());
        let mut look = state.look.clone();
        let result = match answer {
            Ok(badges) => {
                look.badges = Some(badges);
                Ok(())
            }
            Err(error) => {
                look.badges.get_or_insert_with(built_in);
                Err(error)
            }
        };
        state.change(look);
        result
    }

    /// Whom the badges are read for; None: not now.
    fn begin_badges(&self) -> Option<u64> {
        let mut state = self.state();
        let is_due = match state.badges {
            Reading::Never => true,
            Reading::Now => false,
            Reading::EndedAt(end) => end.elapsed() >= FRESH,
        };
        if is_due {
            state.badges = Reading::Now;
        }
        is_due.then_some(state.viewer)
    }

    /// Reads whose ratings the server shows. When it fails, what was known still counts.
    pub fn read_ratings(&self, api: Api) -> Result<Vec<String>, ApiError> {
        let viewer = self.state().viewer;
        let ratings = rating_sources::shown(api)?;
        let mut state = self.state();
        if state.viewer == viewer {
            let look = Look {
                ratings: ratings.clone(),
                ..state.look.clone()
            };
            state.change(look);
        }
        Ok(ratings)
    }
}

impl State {
    fn change(&mut self, look: Look) {
        if self.look != look {
            self.look = look;
            self.version += 1;
        }
    }
}

/// The badges of a server that says nothing of them.
fn built_in() -> CardOverlayPreferencesData {
    from_responses(&FromResponsesArgs {
        effective: None,
        config: None,
    })
}

#[cfg(test)]
mod tests;
