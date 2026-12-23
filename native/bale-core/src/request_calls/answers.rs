//! How an answer that isn't 2xx counts. The server's description names the statuses it explains in a problem document. Any
//! other is the word of something in front of the server, such as a proxy that gave up waiting: that isn't shown, and leaves
//! open what the server did.

use serde::de::IgnoredAny;

use crate::api::{Api, ApiError, Problem, Refusal, Rules};

/// Reads `path`.
pub fn read(api: Api, path: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, ApiError> {
    let answer = api.get_bytes(path, query);
    answer.map_err(|error| in_the_servers_words("GET", error))
}

/// Sends a change at most once. The outer error: nothing was sent.
pub fn send_once(
    api: Api,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<Result<Vec<u8>, ApiError>, ApiError> {
    if api.stop.is_stopped() {
        return Err(ApiError::Stopped);
    }
    Ok(send(api, &Rules::ONCE, method, path, body))
}

/// Sends a change. Its answer says that it was made, and maybe how things stand now.
pub fn send(
    api: Api,
    rules: &Rules,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<Vec<u8>, ApiError> {
    let answer = api.answer(rules, method, path, &[], body)?;
    let refusal = answer.refusal();
    let body = answer.response.body;
    let is_readable = || body.is_empty() || serde_json::from_slice::<IgnoredAny>(&body).is_ok();
    match refusal.status {
        200..=299 => Ok(body),
        // A redirect to nowhere: the generated client took it for an answer without content.
        301 | 302 | 304 => Ok(Vec::new()),
        // Not the server's own, which would be JSON.
        status if is_described(method, status) && !refusal.login_rejected && !is_readable() => {
            Err(ApiError::Unreadable)
        }
        _ => Err(in_the_servers_words(method, ApiError::Refused(refusal))),
    }
}

/// The error without the words that aren't the server's.
fn in_the_servers_words(method: &str, error: ApiError) -> ApiError {
    match error {
        ApiError::Refused(refusal) if !is_described(method, refusal.status) => {
            ApiError::Refused(Refusal {
                problem: Problem::default(),
                ..refusal
            })
        }
        error => error,
    }
}

/// Whether the server's description has a problem document for this status.
fn is_described(method: &str, status: u16) -> bool {
    match status {
        400 | 401 | 403 | 404 | 406 | 409 | 422 | 429 | 500 | 503 => true,
        408 | 413 | 415 => method == "POST",
        _ => false,
    }
}
