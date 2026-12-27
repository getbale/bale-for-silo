//! Why something a session was asked for didn't happen.

use std::io;

use crate::api::ApiError;

#[derive(Debug)]
pub enum SessionError {
    Api(ApiError),
    /// The journal can't be read or written, so nothing was sent.
    Journal(io::Error),
    /// The journal isn't what Bale wrote. It stays as it is.
    DamagedJournal,
    /// The session is not in a state for it.
    Impossible(&'static str),
    /// No place in a film.
    Position,
    /// Bale's own mistake.
    Broken(&'static str),
}

impl From<ApiError> for SessionError {
    fn from(error: ApiError) -> Self {
        SessionError::Api(error)
    }
}

impl From<io::Error> for SessionError {
    fn from(error: io::Error) -> Self {
        SessionError::Journal(error)
    }
}

impl SessionError {
    pub const STOPPED: SessionError = SessionError::Api(ApiError::Stopped);

    /// The server couldn't be asked, or its answer wasn't one: the next report may get through.
    pub fn may_pass(&self) -> bool {
        match self {
            SessionError::Api(error) => !matches!(error, ApiError::Stopped | ApiError::OtherQuery),
            SessionError::DamagedJournal => true,
            _ => false,
        }
    }
}
