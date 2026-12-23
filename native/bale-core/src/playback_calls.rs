//! The player's requests, as calls of `abi_api.rs` (in C#: `PlaybackClient`). C# decides what a start or replan asks for,
//! and whose play it is. Here is how often each request may be sent, and what Bale reads of the answers.
//!
//! What these calls send and get holds stream addresses and grants. So nothing here has a `Debug`, and an error says no
//! more than the server's own problem document and which fields it found wrong.

pub mod connection;
pub mod markers;
pub mod session;
#[cfg(test)]
mod tests;

use crate::api::answer::{self, Document, Field};
use crate::api::{Answer, Api, ApiError, RequestError, Rules};

/// Sends a request by `rules` and reads its answer, None without one. An empty `body` is none.
/// `problems`: as [`answer::read`] takes them.
fn ask<T: Field>(
    api: Api,
    rules: &Rules,
    method: &str,
    path: &str,
    body: &[u8],
    problems: &[u16],
) -> Result<Option<T>, ApiError> {
    let answer = api.answer(rules, method, path, &[], body)?;
    match answer::read(&answer, problems) {
        Ok(document) => Ok(document.and_then(|document| document.read_as())),
        Err(ApiError::Refused(mut refusal)) => {
            refusal.errors = request_errors(&answer, problems);
            Err(ApiError::Refused(refusal))
        }
        Err(error) => Err(error),
    }
}

/// What a problem document says is wrong with the request, for the player's log (`PlaybackProblemLog`).
fn request_errors(answer: &Answer, problems: &[u16]) -> Vec<RequestError> {
    if !problems.contains(&answer.response.status) {
        return Vec::new();
    }
    let document = answer::document(&answer.response).ok().flatten();
    let errors = document.unwrap_or_default().list("errors");
    let read = |error: &Document| RequestError {
        location: error.get("location"),
        code: error.get("code"),
    };
    errors.iter().map(read).collect()
}
