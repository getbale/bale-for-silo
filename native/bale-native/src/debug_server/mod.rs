//! The debug server (`bale_app::debug_server`): what of it needs Windows.

use bale_app::debug_server::history::{History, player_step};

use crate::app_log;

/// What `navlog` tells.
static HISTORY: History = History::new();

/// An entry for `navlog`: ids and names only. From any thread.
pub fn note(kind: &str, detail: &str) {
    HISTORY.add(app_log::utc_now(), kind, detail);
}

/// What the log is told of the player belongs in the history too.
pub fn heard(line: &str) {
    if let Some(step) = player_step(line) {
        note("player", step);
    }
}

pub fn notes(count: usize) -> String {
    HISTORY.last(count)
}
