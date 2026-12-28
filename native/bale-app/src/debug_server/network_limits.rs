//! Whether what the server says of the connection (its reading of the speed, the limit it learned, the lowering that follows)
//! counts for the next playback attempt. In memory only.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::Around;
use super::answer::{Answer, NOT_FOUND};
use super::request::Request;

/// Off from the first film that the debug server starts until the app ends: the server is not to force a transcode on somebody
/// who looks for a fault. On before that, so that the viewer's own films have them. `network-limits` decides instead.
#[derive(Debug, Default)]
pub struct NetworkLimits {
    state: Mutex<State>,
}

#[derive(Clone, Copy, Debug, Default)]
struct State {
    /// Whether they count, once somebody has said so.
    chosen: Option<bool>,
    has_debugged: bool,
}

impl NetworkLimits {
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                chosen: None,
                has_debugged: false,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn are_ignored(&self) -> bool {
        let state = *self.state();
        state.chosen.map_or(state.has_debugged, |are_on| !are_on)
    }

    /// The debug server starts a film of the server's.
    pub fn debugs(&self) {
        self.state().has_debugged = true;
    }

    /// False: there is no such mode.
    fn set(&self, mode: &str) -> bool {
        let mut state = self.state();
        match mode {
            "on" => state.chosen = Some(true),
            "off" => state.chosen = Some(false),
            "default" => *state = State::default(),
            _ => return false,
        }
        true
    }
}

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let limits = around.network_limits();
    let query = &request.query;
    match request.method.as_str() {
        "GET" => {}
        "POST" if query.len() == 1 && query.get("mode").is_some_and(|mode| limits.set(mode)) => {}
        "POST" => return Answer::bad("network-limits requires mode=on|off|default\n"),
        _ => return Answer::text(NOT_FOUND, ""),
    }
    let mode = if limits.are_ignored() { "off" } else { "on" };
    Answer::ok(format!(
        "Network limits: {mode}; applies to the next playback attempt\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_count_until_the_debug_server_starts_a_film() {
        let limits = NetworkLimits::new();
        assert!(!limits.are_ignored());
        limits.debugs();
        assert!(limits.are_ignored());
    }

    #[test]
    fn a_choice_holds_whatever_is_started() {
        let limits = NetworkLimits::new();
        assert!(limits.set("on"));
        limits.debugs();
        assert!(!limits.are_ignored());
        assert!(limits.set("off"));
        assert!(limits.are_ignored());
        // As if nothing had been started either.
        assert!(limits.set("default"));
        assert!(!limits.are_ignored());
        assert!(!limits.set("On") && !limits.set(""));
    }
}
