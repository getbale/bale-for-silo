//! The renewal of a login. One at a time, because the server may give a new refresh token each time and take the old one
//! only once; whoever waits meanwhile uses its result.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use super::{Renewed, SignIn, State};
use crate::api::{ApiError, Refusal, Stop};
use crate::http_request::Failure;

/// A login is renewed this long before it ends, in milliseconds.
pub(super) const MARGIN: i64 = 2 * 60 * 1000;
/// How often a waiting call looks whether it was stopped.
pub(super) const STOP_CHECK: Duration = Duration::from_millis(50);

/// Why a request has no login.
#[derive(Clone, Debug)]
pub enum NoLogin {
    /// Whoever asked is gone.
    Stopped,
    /// Another account or profile acts now than the request is for.
    OtherViewer,
    /// The server refused to renew the login, and the sign-in page is open.
    Over,
    /// The server's answer to the renewal holds no login.
    Empty,
    /// What the renewal failed with.
    Failed(ApiError),
}

/// The right to renew. Whoever has it may wait for the server, so it is no lock.
#[derive(Default)]
pub(super) struct Turn {
    is_taken: Mutex<bool>,
    given_back: Condvar,
}

/// Gives the turn back when it is dropped, also after a panic.
struct HeldTurn(Arc<Turn>);

impl Turn {
    /// None: stopped before it was its turn.
    fn take(self: &Arc<Self>, stop: &Stop) -> Option<HeldTurn> {
        let mut is_taken = (self.is_taken.lock()).unwrap_or_else(PoisonError::into_inner);
        while *is_taken && !stop.is_stopped() {
            is_taken = self
                .given_back
                .wait_timeout(is_taken, STOP_CHECK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        if stop.is_stopped() {
            return None;
        }
        *is_taken = true;
        Some(HeldTurn(self.clone()))
    }
}

impl Drop for HeldTurn {
    fn drop(&mut self) {
        *(self.0.is_taken.lock()).unwrap_or_else(PoisonError::into_inner) = false;
        self.0.given_back.notify_one();
    }
}

/// Where a renewal leaves its result for whoever started it.
#[derive(Default)]
struct Outcome {
    result: Mutex<Option<Result<(), NoLogin>>>,
    done: Condvar,
}

impl SignIn {
    /// Renews the login when it ends soon, or when it is still the one the server refused.
    pub(super) fn renew_if_needed(
        self: &Arc<Self>,
        stop: &Stop,
        rejected: Option<&str>,
    ) -> Result<(), NoLogin> {
        if rejected.is_none() && !self.state().is_due(self.now()) {
            return Ok(());
        }
        let turn = self.turn.take(stop).ok_or(NoLogin::Stopped)?;
        self.wait_for_end(stop)?;
        let Some(refresh_token) = self.to_renew(rejected) else {
            return Ok(());
        };
        // On a thread of its own: when the page that asked is left, the renewal goes on, because the server may have done it
        // by then and its answer would be lost.
        let (sign_in, place) = (self.clone(), Arc::<Outcome>::default());
        let answer = place.clone();
        let spawned = std::thread::Builder::new()
            .name("bale-renewal".into())
            .spawn(move || {
                let result = sign_in.renew(refresh_token);
                // The next in the queue looks at the login again before it sends anything.
                drop(turn);
                *(place.result.lock()).unwrap_or_else(PoisonError::into_inner) = Some(result);
                place.done.notify_all();
            });
        if spawned.is_err() {
            return Err(NoLogin::Failed(ApiError::NoAnswer(Failure::Other)));
        }
        answer.wait(stop)
    }

    /// The refresh token to send; None: another request renewed the login, or somebody signed out.
    fn to_renew(&self, rejected: Option<&str>) -> Option<String> {
        let state = self.state();
        let is_still_refused = rejected.is_some() && state.access_token.as_deref() == rejected;
        (state.is_due(self.now()) || is_still_refused)
            .then(|| state.refresh_token.clone())
            .flatten()
    }

    fn renew(&self, sent: String) -> Result<(), NoLogin> {
        let kept_as = {
            let state = self.state();
            // Signed out since: the token is nobody's any more.
            if state.refresh_token.as_ref() != Some(&sent) {
                return Ok(());
            }
            state.kept_as.clone()
        };
        let answered = (self.renew)(&sent);
        match answered {
            Ok(tokens) => {
                let tokens = tokens.unwrap_or_default();
                let access_token = tokens.access_token.ok_or(NoLogin::Empty)?;
                let mut renewed = Renewed {
                    kept_as,
                    refresh_token: tokens.refresh_token.unwrap_or_else(|| sent.clone()),
                    sent,
                    access_token,
                    expires_at: self.end_of(tokens.expires_in),
                    is_in_use: false,
                };
                renewed.is_in_use = self.adopt(&renewed);
                if let Some(owner) = self.owner() {
                    owner.renewed(&renewed);
                }
                Ok(())
            }
            Err(error) => {
                if ends_the_session(&error) && self.state().refresh_token.as_ref() == Some(&sent) {
                    self.end();
                }
                Err(NoLogin::Failed(error))
            }
        }
    }

    /// Signs in with a refresh token that somebody saved. False: the server doesn't take it any more, and the session is over.
    pub fn resume(&self, refresh_token: String) -> Result<bool, NoLogin> {
        let tokens = match (self.renew)(&refresh_token) {
            Ok(tokens) => tokens.unwrap_or_default(),
            Err(error) if ends_the_session(&error) => {
                self.end();
                return Ok(false);
            }
            Err(error) => return Err(NoLogin::Failed(error)),
        };
        let access_token = tokens.access_token.ok_or(NoLogin::Empty)?;
        let renewed = Renewed {
            kept_as: None,
            refresh_token: (tokens.refresh_token).unwrap_or_else(|| refresh_token.clone()),
            sent: refresh_token,
            access_token,
            expires_at: self.end_of(tokens.expires_in),
            is_in_use: true,
        };
        self.change(|state| {
            state.ending = None;
            state.take_over(&renewed);
        });
        if let Some(owner) = self.owner() {
            owner.renewed(&renewed);
        }
        Ok(true)
    }

    /// This login is one that somebody else renewed for the same saved account: the server doesn't take it any more.
    pub(crate) fn take_renewed(&self, key: &str, renewed: &Renewed) {
        self.change(|state| {
            if state.kept_as.as_deref() == Some(key)
                && state.refresh_token.as_ref() == Some(&renewed.sent)
            {
                state.take_over(renewed);
            }
        });
    }

    /// Whoever signed out or in while the server was thinking has the login now: it is never brought back or replaced.
    fn adopt(&self, renewed: &Renewed) -> bool {
        self.change(|state| {
            let is_unchanged = state.refresh_token.as_ref() == Some(&renewed.sent);
            if is_unchanged {
                state.take_over(renewed);
            }
            is_unchanged
        })
    }
}

impl State {
    fn take_over(&mut self, renewed: &Renewed) {
        self.access_token = Some(renewed.access_token.clone());
        self.refresh_token = Some(renewed.refresh_token.clone());
        self.expires_at = renewed.expires_at;
    }
}

impl Outcome {
    fn wait(&self, stop: &Stop) -> Result<(), NoLogin> {
        let mut result = (self.result.lock()).unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(result) = result.take() {
                return result;
            }
            if stop.is_stopped() {
                return Err(NoLogin::Stopped);
            }
            result = self
                .done
                .wait_timeout(result, STOP_CHECK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// Only the server's own refusal proves that a session is over, never an outage. What a proxy or another host says is no such
/// refusal: account_calls/session.rs calls it unreadable.
fn ends_the_session(error: &ApiError) -> bool {
    matches!(
        error,
        ApiError::Refused(Refusal {
            status: 400 | 401 | 403,
            unreadable: false,
            ..
        })
    )
}
