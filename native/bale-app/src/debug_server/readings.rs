//! `log`, `navlog` and `artwork-loads`: what the app has written down.

use super::Around;
use super::answer::Answer;
use super::history::{History, KEEPS};
use super::request::{Query, Request};

const COUNT: usize = 50;

/// The number to ask from next, then the lines after the one that is asked from.
pub fn log(query: &Query, around: &impl Around) -> Answer {
    let since = query.get("since").and_then(|since| since.parse().ok());
    let (lines, next) = around.log_since(since.unwrap_or(0));
    let lines: String = lines.iter().map(|line| format!("{line}\n")).collect();
    Answer::ok(format!("{next}\n{lines}"))
}

pub fn navlog(query: &Query, history: &History) -> Answer {
    let count = query.get("n").map_or(Some(COUNT), count);
    match count.filter(|_| query.has_only(&["n"])) {
        Some(count) => Answer::ok(history.last(count)),
        None => Answer::bad("navlog n must be 1 to 200 (default 50)\n"),
    }
}

/// What the pictures of the last pages took; a POST ends the count and takes the pictures off this Xbox.
pub fn artwork_loads(request: &Request, around: &impl Around) -> Answer {
    if !request.query.is_empty() {
        return Answer::bad(format!("usage: {} /artwork-loads\n", request.method));
    }
    let said = around.artwork_loads(request.method == "POST");
    said.map_or_else(|refused| refused, Answer::ok)
}

fn count(text: &str) -> Option<usize> {
    let is_number = text.bytes().all(|b| b.is_ascii_digit());
    let count = text.parse().ok().filter(|_| is_number)?;
    (1..=KEEPS).contains(&count).then_some(count)
}
