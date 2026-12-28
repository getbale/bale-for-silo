//! The debug server (`bale_app::debug_server`): what of it needs Windows. One thread listens, and each request has one of its own,
//! so that a command that takes long keeps no other from its answer. For a console on a trusted network: it has no sign-in.

pub mod host;
mod listener;

use std::sync::Arc;

use bale_app::debug_server::Around;
use bale_app::debug_server::answer::Answer;
use bale_app::debug_server::history::{History, player_step};
use bale_app::debug_server::request::Request;

use self::host::Host;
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

/// What a request finds in this program.
struct Server {
    host: Option<Host>,
}

/// The host answers what isn't Rust's yet; a program without one has none of that.
pub fn start(host: Option<Host>) {
    listener::start(Arc::new(Server { host }));
}

impl Around for Server {
    fn log_since(&self, since: i64) -> (Vec<String>, i64) {
        app_log::log().since(since)
    }

    fn history(&self) -> &History {
        &HISTORY
    }

    fn ask_host(&self, request: &Request) -> Option<Answer> {
        self.host.map(|host| host.ask(request))
    }
}
