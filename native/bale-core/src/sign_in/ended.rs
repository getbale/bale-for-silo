//! The end of a session: the server refused to renew the login. It is a change of the whole app, so every request that still
//! waits, and every new one, fails only once the owner has shown the way to sign in again.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

use super::renewal::STOP_CHECK;
use super::{NoLogin, SignIn};
use crate::api::Stop;

#[derive(Default)]
pub(super) struct Ending {
    is_shown: Mutex<bool>,
    shown: Condvar,
}

/// Lets the requests go on when it is dropped, also after a panic.
struct Shown(Arc<Ending>);

impl Drop for Shown {
    fn drop(&mut self) {
        *(self.0.is_shown.lock()).unwrap_or_else(PoisonError::into_inner) = true;
        self.0.shown.notify_all();
    }
}

impl SignIn {
    /// Fails once the session is over. The first to find out also tells the owner.
    pub(super) fn wait_for_end(&self, stop: &Stop) -> Result<(), NoLogin> {
        let Some(ending) = self.state().ending.clone() else {
            return Ok(());
        };
        let mut is_shown = (ending.is_shown.lock()).unwrap_or_else(PoisonError::into_inner);
        while !*is_shown {
            if stop.is_stopped() {
                return Err(NoLogin::Stopped);
            }
            is_shown = ending
                .shown
                .wait_timeout(is_shown, STOP_CHECK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        Err(NoLogin::Over)
    }

    /// The server took the login back. Only the renewal says so, and it holds the turn: nobody else ends it meanwhile.
    pub(super) fn end(&self) {
        let ending = Arc::<Ending>::default();
        self.state().ending = Some(ending.clone());
        let _shown = Shown(ending);
        self.forget();
        if let Some(owner) = self.owner() {
            owner.ended();
        }
    }
}
