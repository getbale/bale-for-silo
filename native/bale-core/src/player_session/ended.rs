//! What an answer says about a session that is no more. The server ended it for good (410), and the player leaves: a new
//! plan or a new session would undo that. Or the server doesn't know it anymore (404, after an idle time or its restart),
//! and the player starts a new one from the same place.
//!
//! Silo-android's PlaybackSessionLifecycle.kt, silo-server's playback_service.go (`stoppedAttemptError`).

use super::error::SessionError;
use crate::api::{ApiError, Problem};

/// silo-server apiv2/problem.go `ProblemTypeOrigin`: what follows it is the problem's code.
const PROBLEM_ORIGIN: &str = "https://siloserver.org/docs/api/v2/problems/";

/// Why the server ended a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerEnd {
    /// The server gave no reason, or one that Bale doesn't know.
    Unspecified,
    Administrator,
    /// 30 minutes without media or a later place.
    NoProgress,
    /// Paused past the server's limit. Only for a start with `paused_timeout_v1`.
    PausedTimeout,
}

impl ServerEnd {
    /// Its word in the log.
    pub fn name(self) -> &'static str {
        match self {
            ServerEnd::Unspecified => "unspecified",
            ServerEnd::Administrator => "administrator",
            ServerEnd::NoProgress => "no_progress",
            ServerEnd::PausedTimeout => "paused_timeout",
        }
    }
}

fn problem(error: &SessionError, status: u16) -> Option<(&Problem, &str)> {
    let SessionError::Api(ApiError::Refused(refusal)) = error else {
        return None;
    };
    // A page of some other machine says nothing about the session.
    if refusal.status != status || refusal.unreadable {
        return None;
    }
    let kind = refusal.problem.kind.as_deref()?;
    Some((&refusal.problem, kind.strip_prefix(PROBLEM_ORIGIN)?))
}

pub fn server_end(error: &SessionError) -> Option<ServerEnd> {
    let (problem, code) = problem(error, 410)?;
    match (code, problem.reason.as_deref()) {
        ("playback_session_paused_timeout", _) => Some(ServerEnd::PausedTimeout),
        ("playback_session_ended", Some("admin")) => Some(ServerEnd::Administrator),
        ("playback_session_ended", Some("no_progress")) => Some(ServerEnd::NoProgress),
        ("playback_session_ended", _) => Some(ServerEnd::Unspecified),
        _ => None,
    }
}

/// A 404 without one of these codes, such as a proxy's, doesn't count.
pub fn is_lost(error: &SessionError) -> bool {
    problem(error, 404)
        .is_some_and(|(_, code)| ["playback_session_not_found", "not_found"].contains(&code))
}

/// What the player hears with a failure that ends its session: the end's name, or `lost`.
pub fn session_over(error: &SessionError) -> Option<&'static str> {
    match server_end(error) {
        Some(end) => Some(end.name()),
        None => is_lost(error).then_some("lost"),
    }
}
