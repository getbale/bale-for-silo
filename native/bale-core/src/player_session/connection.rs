//! The server as one viewer's sessions reach it. Every request carries that viewer's login and profile, and an answer
//! counts only while they are still the ones who watch.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use super::error::SessionError;
use crate::api::{Api, ApiError, Stop};
use crate::api_session::ApiSession;
use crate::sign_in::{
    ActingAs, Asking, Headers, MayRefuseLogin, NoLogin, Renewal, SignIn, Unanswered, Viewer,
};

pub struct Connection {
    session: Arc<ApiSession>,
    sign_in: Arc<SignIn>,
    viewer: ActingAs,
}

/// How long somebody waits.
#[derive(Clone, Default)]
pub struct Patience {
    pub stop: Arc<Stop>,
    pub until: Option<Instant>,
}

impl Connection {
    /// None: nobody can sign in with that session.
    pub fn new(session: Arc<ApiSession>, viewer: Viewer) -> Option<Self> {
        let sign_in = session.sign_in()?.clone();
        Some(Connection {
            session,
            sign_in,
            viewer: ActingAs::Viewer(viewer),
        })
    }

    /// Another viewer is no failure of the server's: it ends whatever this one still wanted.
    pub fn check(&self) -> Result<(), SessionError> {
        self.sign_in
            .check(&self.viewer)
            .map_err(|_| SessionError::STOPPED)
    }

    /// Asks on this thread. A stop ends it at the answer's next bytes.
    pub fn ask<T>(
        &self,
        stop: &Stop,
        renewal: Renewal,
        call: impl Fn(Api) -> Result<T, ApiError>,
    ) -> Result<T, SessionError> {
        let asking = Asking {
            server: &self.session.server,
            acting: &self.viewer,
            stop,
            renewal,
        };
        let answered = self.sign_in.ask(asking, call);
        let answer = answered.map_err(|why| why.for_player())?;
        self.check()?;
        Ok(answer)
    }

    /// What the viewer's requests carry now, for a reader that sends them itself. `rejected`: the token the server has just
    /// refused, which is renewed first.
    pub fn headers(&self, stop: &Stop, rejected: Option<&str>) -> Result<Headers, NoLogin> {
        self.sign_in.headers(&self.viewer, stop, rejected)
    }

    /// Without a slash at its end.
    pub fn address(&self) -> &str {
        &self.session.server
    }

    /// Fetches a file with the viewer's login, once more after the server refused it. On this thread.
    pub fn fetch<T, E: MayRefuseLogin>(
        &self,
        stop: &Stop,
        call: impl Fn(Api) -> Result<T, E>,
    ) -> Result<T, Unanswered<E>> {
        let asking = Asking {
            server: &self.session.server,
            acting: &self.viewer,
            stop,
            renewal: Renewal::Once,
        };
        self.sign_in.ask(asking, call)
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
