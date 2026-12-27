//! The server as one viewer's sessions reach it. Every request carries that viewer's login and profile, and an answer
//! counts only while they are still the ones who watch.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use super::error::SessionError;
use crate::abi_api::ApiSession;
use crate::api::{Api, ApiError, Stop};
use crate::login_source::{LoginSource, Renewal};

pub struct Connection {
    pub session: Arc<ApiSession>,
    pub login: LoginSource,
    pub is_current: Box<dyn Fn() -> bool + Send + Sync>,
}

/// How long somebody waits.
#[derive(Clone, Default)]
pub struct Patience {
    pub stop: Arc<Stop>,
    pub until: Option<Instant>,
}

impl Connection {
    /// Another viewer is no failure of the server's: it ends whatever this one still wanted.
    pub fn check(&self) -> Result<(), SessionError> {
        match (self.is_current)() {
            true => Ok(()),
            false => Err(SessionError::STOPPED),
        }
    }

    /// Asks on this thread. A stop ends it at the answer's next bytes.
    pub fn ask<T>(
        &self,
        stop: &Stop,
        renewal: Renewal,
        call: impl Fn(Api) -> Result<T, ApiError>,
    ) -> Result<T, SessionError> {
        let answer = self.login.ask(&self.session.server, stop, renewal, call)?;
        self.check()?;
        Ok(answer)
    }

    /// Asks on a thread of its own, so that a stop is heard at once even from a server that says nothing.
    pub fn ask_aside<T: Send + 'static>(
        self: &Arc<Self>,
        patience: &Patience,
        renewal: Renewal,
        call: impl Fn(Api) -> Result<T, ApiError> + Send + 'static,
    ) -> Result<T, SessionError> {
        let answer = Arc::new(Mutex::new(None));
        let (connection, stop, place) = (self.clone(), patience.stop.clone(), answer.clone());
        std::thread::Builder::new()
            .name("bale-session-post".into())
            .spawn(move || {
                let ask = || connection.ask(&stop, renewal, call);
                let result = catch_unwind(AssertUnwindSafe(ask))
                    .unwrap_or(Err(SessionError::Broken("a request panicked")));
                *place.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
                stop.wake();
            })?;
        let take = || answer.lock().unwrap_or_else(PoisonError::into_inner).take();
        let mut result = None;
        patience.stop.wait_for(patience.until, || {
            result = take();
            result.is_some()
        });
        result.unwrap_or_else(|| {
            // Out of time: the request ends too.
            patience.stop.stop();
            Err(SessionError::STOPPED)
        })
    }
}
