//! The debug server (docs/debug-tools.md, `scripts/bale-debug.sh`): what it is asked and what it says, without the sockets, the
//! window and the threads, which native/bale-native/src/debug_server has ([`Around`]). Only in builds with the feature
//! `debug-probes`.

pub mod answer;
pub mod history;
pub mod ids;
mod readings;
pub mod request;
mod routes;
#[cfg(test)]
mod tests;

use std::panic::{AssertUnwindSafe, catch_unwind};

use self::answer::{Answer, NOT_FOUND};
use self::history::History;
use self::request::Request;

/// What the server has around it.
pub trait Around {
    /// The log's lines after number `since`, and the number to ask from next.
    fn log_since(&self, since: i64) -> (Vec<String>, i64);
    fn history(&self) -> &History;
    /// What isn't answered here goes to the program's host. None: it has none.
    fn ask_host(&self, request: &Request) -> Option<Answer>;
}

/// The answer to a request's first line. A command that panics has failed, and the server goes on.
pub fn answer(line: &str, around: &impl Around) -> Answer {
    let Some(request) = Request::read(line) else {
        return Answer::bad("bad request\n");
    };
    let answer = catch_unwind(AssertUnwindSafe(|| route(&request, around)));
    let answer = answer.unwrap_or_else(|_| Answer::panicked());
    if answer.is_unknown() {
        return Answer::text(NOT_FOUND, routes::unknown());
    }
    answer
}

fn route(request: &Request, around: &impl Around) -> Answer {
    if request.query.has_repeats() && routes::takes_keys_once(&request.path) {
        return Answer::bad("query keys must appear at most once\n");
    }
    let nobodys = || Answer::text(NOT_FOUND, "");
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/log") => readings::log(&request.query, around),
        ("GET", "/navlog") => readings::navlog(&request.query, around.history()),
        (_, path) if routes::is_hosts(path) => around
            .ask_host(request)
            .unwrap_or_else(|| Answer::text(NOT_FOUND, routes::without_host(path))),
        _ => nobodys(),
    }
}
