//! `speed`: what is known of the connection to the server, a check of it, or Test speed as Settings has it.

use super::Around;
use super::answer::{Answer, NOT_FOUND};
use super::request::Request;

/// A check has read what it reads by then.
const CHECK_MS: u64 = 9000;
/// What a test found is written down a moment after it is over.
const TEST_IS_KNOWN_MS: u64 = 200;

pub fn answer(request: &Request, around: &impl Around) -> Answer {
    let mut before = "";
    match (request.method.as_str(), request.query.get("mode")) {
        ("GET", _) => {}
        ("POST", Some("check")) => {
            around.check_connection();
            around.sleep(CHECK_MS);
        }
        ("POST", Some("test")) => {
            if !around.test_connection() {
                before = "Test speed not run (media active or no schedule)\n";
            }
            around.sleep(TEST_IS_KNOWN_MS);
        }
        ("POST", _) => return Answer::ok("mode must be check or test\n"),
        _ => return Answer::text(NOT_FOUND, ""),
    }
    let known = around.connection();
    known.map_or_else(
        |refused| refused,
        |known| Answer::ok(format!("{before}{known}")),
    )
}
