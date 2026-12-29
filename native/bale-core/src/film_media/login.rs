//! Whose login the requests for a film carry.

use super::Media;
use crate::api::Stop;
use crate::film_order::Failure;
use crate::player_session::connection::Connection;
use crate::sign_in::Headers;

/// Whoever plays the film.
pub trait Login: Send + Sync {
    /// The headers of the moment. `rejected`: the token the server has just refused, which is renewed first. May wait for
    /// the server; `stop` ends that.
    fn headers(&self, stop: &Stop, rejected: Option<&str>) -> Result<Headers, Failure>;
}

impl Login for Connection {
    fn headers(&self, stop: &Stop, rejected: Option<&str>) -> Result<Headers, Failure> {
        Connection::headers(self, stop, rejected).map_err(Failure::of_login)
    }
}

/// A debug file is nobody's.
#[cfg(any(test, feature = "debug-probes"))]
pub struct NoOwner;

#[cfg(any(test, feature = "debug-probes"))]
impl Login for NoOwner {
    fn headers(&self, _: &Stop, _: Option<&str>) -> Result<Headers, Failure> {
        Ok(Headers::new())
    }
}

impl Media {
    /// Everything that a request for this film carries but its range.
    pub(super) fn headers(
        &self,
        login: &dyn Login,
        stop: &Stop,
        rejected: Option<&str>,
    ) -> Result<Headers, Failure> {
        let mut headers = login.headers(stop, rejected)?;
        // The server reads a header's first value: the viewer's own can't be replaced by the plan.
        headers.extend(self.headers.iter().cloned());
        Ok(headers)
    }
}
