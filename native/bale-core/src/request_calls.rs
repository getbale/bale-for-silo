//! What the Requests pages of native/bale-app read and change (docs/ui/behavior-spec.md PM-Req and PM-ReqList), and what
//! the server lets the viewer do (in C#: `RequestsFeed`). A request that starts a download is never sent twice by itself: `writes.rs`.

mod answers;
mod card;
mod list;
mod memory;
mod own_requests;
mod requested_title;
mod rows;
#[cfg(feature = "debug-probes")]
mod sample;
mod writes;

use std::panic::resume_unwind;

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError, encoded};
use crate::catalog::wire::requests::{
    DiscoverSection, Discovery, FeatureState, RequestDetail, RequestsStatus,
};
use crate::dotnet::is_blank;
use crate::page_calls::{ends_call, read_answer, unless_ended};
use memory::Features;
use own_requests::own_requests;
use rows::rows;

pub use card::{LoadedTitle, RequestCard};
pub use list::{CardFocus, ListFocus, Offer, OfferedAction, RequestList, RequestRow};
pub use memory::{RequestsMemory, TitleId};
pub use requested_title::{Doing, RequestedTitle, Shown};
#[cfg(feature = "debug-probes")]
pub use sample::sample;
pub use writes::{
    CreateArguments, FollowArguments, Followed, Outcome, RequestArguments, cancel, create, follow,
    is_uncertain, remove,
};

/// Whose call it is: C# counts the viewers, and the memory knows whose it is by that number.
#[derive(Deserialize)]
pub struct ViewerArguments {
    pub viewer: u64,
}

pub struct TitleArguments {
    pub viewer: u64,
    pub media_type: String,
    pub id: i64,
    /// Reads the own requests also when the last read still counts.
    pub force: bool,
}

/// What the server lets the viewer do, and its own words for `GET /rust-requests`.
#[derive(Debug, PartialEq, Serialize)]
pub struct Status {
    enabled: bool,
    follow_supported: bool,
    remove_supported: bool,
    summary: String,
}

impl Status {
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn summary(&self) -> &str {
        &self.summary
    }
}

/// A failure leaves what the memory knows as it was.
pub fn status(
    api: Api,
    memory: &RequestsMemory,
    arguments: &ViewerArguments,
) -> Result<Status, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let answer = answers::read(api, "/api/v2/requests/status", &[]);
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

/// The viewer's own requests, read anew, and the discover shelves. The page waits for both: a row that came later would
/// push a card with focus down (TvRequestsPage.kt).
pub fn list(
    api: Api,
    memory: &RequestsMemory,
    arguments: &ViewerArguments,
) -> Result<RequestList, ApiError> {
    const INCOMPLETE: ApiError =
        ApiError::Invalid("The server returned incomplete request discovery.");
    let viewer = memory.viewer(arguments.viewer)?;
    let (discovery, own) = std::thread::scope(|scope| {
        let own = scope.spawn(|| own_requests(api, &viewer, true));
        let discovery = answers::read(api, "/api/v2/requests/discover", &[]);
        let discovery = discovery.and_then(|answer| read_answer::<Discovery>(&answer));
        let own = own.join().unwrap_or_else(|panic| resume_unwind(panic));
        (discovery, own)
    });
    viewer.check()?;
    let own = match own {
        // Before an error of discover, which a new login may not have.
        Err(error) if ends_call(&error) => return Err(error),
        own => own,
    };
    let (discovery, own) = (discovery?, own?);
    let is_complete =
        |section: &DiscoverSection| section.results.is_some() && !is_blank(section.key.as_deref());
    let sections = discovery.items.as_ref().ok_or(INCOMPLETE)?;
    if !sections.0.iter().all(is_complete) {
        return Err(INCOMPLETE);
    }
    Ok(RequestList::new(viewer, rows(&own, &discovery)))
}

/// A title that can be requested, and the viewer's own requests as they count or, with `force`, read anew.
pub fn title(
    api: Api,
    memory: &RequestsMemory,
    arguments: &TitleArguments,
) -> Result<RequestedTitle, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let id = TitleId {
        media_type: arguments.media_type.clone(),
        tmdb_id: arguments.id,
    };
    let media_type = encoded(&id.media_type);
    let path = format!("/api/v2/requests/detail/{media_type}/{}", id.tmdb_id);
    let answer = answers::read(api, &path, &[]);
    viewer.check()?;
    let detail: RequestDetail = read_answer(&answer?)?;
    let is_asked = detail.tmdb_id == Some(id.tmdb_id)
        && detail.media_type.as_deref() == Some(id.media_type.as_str());
    if !is_asked || detail.request.is_none() || is_blank(detail.title.as_deref()) {
        return Err(ApiError::Invalid(
            "The server returned incomplete request details.",
        ));
    }
    // The title is of use without them (RequestDetailViewModel.kt).
    unless_ended(own_requests(api, &viewer, arguments.force))?;
    viewer.check()?;
    Ok(RequestedTitle::new(viewer, id, detail))
}

#[cfg(test)]
mod tests;
