//! One Silo server as one client uses it: the login its calls carry, and what they remember for each other.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::api::{Api, ApiError, Stop};
use crate::session_memory::Memory;
use crate::sign_in::{ActingAs, Asking, Headers, Renewal, SignIn};

/// What a session's calls say of who asks.
#[derive(Clone)]
pub enum Login {
    /// Nothing at all.
    Nobody,
    /// Only the app and the device. A refusal is an answer like any other.
    Device(Headers),
    SignedIn(Arc<SignIn>),
}

pub struct ApiSession {
    /// Its address without a slash at its end.
    pub server: String,
    pub login: Login,
    /// Tells sessions apart as long as the program runs.
    id: u64,
    pub memory: Arc<Memory>,
}

impl ApiSession {
    fn new(server: String, login: Login, memory: Arc<Memory>) -> Self {
        static OPENED: AtomicU64 = AtomicU64::new(1);
        Self {
            server,
            login,
            id: OPENED.fetch_add(1, Ordering::Relaxed),
            memory,
        }
    }

    /// For somebody who signs in, or whose login is restored. `device`: what every request says of the app and the device.
    pub fn of_viewer(server: String, device: Headers) -> Self {
        let memory = Arc::<Memory>::default();
        let sign_in = SignIn::new(server.clone(), device, memory.clone());
        Self::new(server, Login::SignedIn(sign_in), memory)
    }

    /// For what this device asks whoever is signed in, such as a server that nobody chose yet.
    pub fn of_device(server: String, device: Headers) -> Self {
        Self::new(server, Login::Device(device), Arc::default())
    }

    /// For a page before anyone is signed in. It has no server and no headers either: such a page's calls bring their own.
    pub fn of_nobody() -> Self {
        Self::new(String::new(), Login::Nobody, Arc::default())
    }

    #[cfg(test)]
    pub(crate) fn with_sign_in(server: String, sign_in: Arc<SignIn>, memory: Arc<Memory>) -> Self {
        Self::new(server, Login::SignedIn(sign_in), memory)
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// The server for one request with these headers.
    pub fn api<'a>(&'a self, headers: &'a Headers, stop: &'a Stop) -> Api<'a> {
        Api {
            server: &self.server,
            headers,
            stop,
        }
    }

    pub fn sign_in(&self) -> Option<&Arc<SignIn>> {
        match &self.login {
            Login::SignedIn(sign_in) => Some(sign_in),
            Login::Device(_) | Login::Nobody => None,
        }
    }

    /// Looks up what the session remembers for the profile of the moment, on the caller's own thread: `find` asks the
    /// server nothing and doesn't wait. None also when the login has to be renewed first.
    pub fn at_hand<T>(&self, find: impl FnOnce(Api) -> Option<T>) -> Option<T> {
        let headers = self.sign_in()?.headers_at_hand(&ActingAs::Current)?;
        find(self.api(&headers, &Stop::default()))
    }

    /// Runs a page's call with the login of the moment, and once more with a renewed one when the server refused it.
    pub fn with_login<T>(
        &self,
        stop: &Stop,
        call: impl Fn(Api) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let sign_in = match &self.login {
            Login::Nobody => return call(self.api(&Headers::new(), stop)),
            Login::Device(headers) => return call(self.api(headers, stop)),
            Login::SignedIn(sign_in) => sign_in,
        };
        let asking = Asking {
            server: &self.server,
            acting: &ActingAs::Current,
            stop,
            renewal: Renewal::Once,
        };
        sign_in.ask(asking, call).map_err(|why| why.for_page())
    }
}
