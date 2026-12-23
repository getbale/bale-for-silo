//! What the Requests pages read and change, as calls of `abi_api.rs` (in C#: `RequestsFeed`; docs/ui/behavior-spec.md
//! PM-Req and PM-ReqList). A request that starts a download is never sent twice by itself: `writes.rs`.

#[expect(
    dead_code,
    reason = "the next change brings the pages, which use it all"
)]
mod memory;
#[expect(
    dead_code,
    reason = "the next change brings the pages, which use it all"
)]
mod own_requests;
mod writes;

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError};
use crate::catalog::wire::requests::{FeatureState, RequestsStatus};
use crate::page_calls::read_answer;
use memory::Features;

pub use memory::RequestsMemory;
pub use writes::{cancel, create, follow, remove};

#[derive(Deserialize)]
pub struct StatusArguments {
    viewer: u64,
}

/// What the server lets the viewer do, and its own words for `GET /rust-requests`.
#[derive(Debug, PartialEq, Serialize)]
pub struct Status {
    enabled: bool,
    follow_supported: bool,
    remove_supported: bool,
    summary: String,
}

/// A failure leaves what the memory knows as it was.
pub fn status(
    api: Api,
    memory: &RequestsMemory,
    arguments: &StatusArguments,
) -> Result<Status, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let answer = api.get_bytes("/api/v2/requests/status", &[]);
    viewer.check()?;
    let answer = answer?;
    if answer.is_empty() {
        return Err(ApiError::Invalid(
            "The server returned an empty requests status.",
        ));
    }
    let answer: RequestsStatus = read_answer(&answer)?;
    let is_true = |flag| flag == Some(true);
    let enabled = is_true(answer.requests_enabled)
        && is_true(answer.allowed)
        && answer.state == Some(FeatureState::Available);
    let features = Features {
        enabled,
        follow: enabled && is_true(answer.follow_supported),
        remove: enabled && is_true(answer.remove_failed_supported),
    };
    viewer.state()?.set_features(features);
    Ok(Status {
        enabled,
        follow_supported: features.follow,
        remove_supported: features.remove,
        summary: summary(&answer),
    })
}

fn summary(answer: &RequestsStatus) -> String {
    let flag = |value: Option<bool>| value.map_or("null".to_owned(), |value| value.to_string());
    format!(
        "requests_enabled={}, allowed={}, state={}, follow_supported={}, remove_failed_supported={}",
        flag(answer.requests_enabled),
        flag(answer.allowed),
        answer.state.map_or("null", FeatureState::name),
        flag(answer.follow_supported),
        flag(answer.remove_failed_supported),
    )
}

#[cfg(test)]
mod tests;
