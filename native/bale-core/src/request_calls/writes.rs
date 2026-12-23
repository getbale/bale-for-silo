//! The changes the viewer makes. A new request, a cancellation and a removal are sent once, whatever becomes of them
//! ([`Rules::ONCE`]): when no usable answer comes, the server may have acted all the same (`RequestMutations.kt`). Only a
//! refused login ends such a call with nothing done, and C# starts it again with a new one.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use super::memory::{RequestsMemory, State, TitleId, Viewer, Write};
use super::own_requests::OwnRequest;
use crate::api::{Api, ApiError, Problem, Rules, encoded};
use crate::catalog::wire::requests::{MediaRequest, RequestState};
use crate::http_request::Failure;
use crate::page_calls::read_answer;

/// How a change went when the call didn't fail.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Done,
    /// The request to remove was gone already.
    Gone,
    /// The request to remove isn't a failed one any more.
    Changed,
    /// It isn't allowed now, or one like it is on its way.
    NotSent,
    /// The server may have acted.
    Unconfirmed,
}

/// What the server needs to know of a title, in the order of the generated client's `MediaRequestCreate`.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
pub struct NewRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imdb_id: Option<String>,
    pub media_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub poster_path: Option<String>,
    pub title: String,
    pub tmdb_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tvdb_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i64>,
}

#[derive(Deserialize)]
pub struct CreateArguments {
    viewer: u64,
    /// The answer to the title page's question `create`.
    title: NewRequest,
}

#[derive(Deserialize)]
pub struct RequestArguments {
    viewer: u64,
    id: String,
}

#[derive(Deserialize)]
pub struct FollowArguments {
    viewer: u64,
    #[serde(rename = "type")]
    media_type: String,
    id: i64,
    on: bool,
}

#[derive(Serialize)]
pub struct Followed {
    outcome: Outcome,
    /// How the title stands now, for the page's edit `request`; None once it isn't followed any more.
    request: Option<FollowState>,
}

/// The server's `RequestMediaState` on its way through C#.
#[derive(Debug, Deserialize, Serialize)]
pub struct FollowState {
    pub state: Option<String>,
    pub status: Option<String>,
    pub reason: Option<String>,
    pub requestable: Option<bool>,
    pub requested_by_viewer: Option<bool>,
    pub request_id: Option<String>,
    pub following: bool,
}

pub fn create(
    api: Api,
    memory: &RequestsMemory,
    arguments: &CreateArguments,
) -> Result<Outcome, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let title = TitleId {
        media_type: arguments.title.media_type.clone(),
        tmdb_id: arguments.title.tmdb_id,
    };
    let write = Write::Create(title.clone());
    let under_way = viewer.begin(write, |state| state.allows_create(&title, Instant::now()))?;
    let Some(_under_way) = under_way else {
        return Ok(Outcome::NotSent);
    };
    let body = serde_json::to_vec(&arguments.title).unwrap_or_default();
    let sent = send_once(api, "POST", "/api/v2/requests", &body)?;
    confirmed(&viewer, sent, |state| {
        state.hold_submission(title, Instant::now());
    })
}

pub fn cancel(
    api: Api,
    memory: &RequestsMemory,
    arguments: &RequestArguments,
) -> Result<Outcome, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let request = viewer.state()?.request(&arguments.id).cloned();
    let Some(request) = request else {
        return Ok(Outcome::NotSent);
    };
    let write = Write::Cancel(arguments.id.clone());
    let under_way = viewer.begin(write, |state| state.allows_cancel(&request, Instant::now()))?;
    let Some(_under_way) = under_way else {
        return Ok(Outcome::NotSent);
    };
    let path = format!("/api/v2/requests/{}/cancel", encoded(&arguments.id));
    let sent = send_once(api, "POST", &path, b"{}")?;
    confirmed(&viewer, sent, |state| {
        state.hold_cancellation(&request, Instant::now());
    })
}

/// Takes a failed request off the viewer's list. Nothing is held after an unconfirmed one: a second removal of a request
/// that is gone answers 404 and changes nothing.
pub fn remove(
    api: Api,
    memory: &RequestsMemory,
    arguments: &RequestArguments,
) -> Result<Outcome, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let id = &arguments.id;
    let under_way = viewer.begin(Write::Remove, |state| {
        let request = state.request(id);
        request.is_some_and(|request| state.allows_remove(request))
    })?;
    let Some(_under_way) = under_way else {
        return Ok(Outcome::NotSent);
    };
    let path = format!("/api/v2/requests/{}", encoded(id));
    let sent = send_once(api, "DELETE", &path, b"")?;
    let mut state = viewer.state()?;
    match sent {
        Ok(_) => {
            state.confirm_removal(id);
            Ok(Outcome::Done)
        }
        Err(ApiError::Refused(refusal)) if refusal.status == 404 => {
            state.confirm_removal(id);
            Ok(Outcome::Gone)
        }
        Err(ApiError::Refused(refusal))
            if refusal.status == 409 && problem_code(&refusal.problem) == Some("conflict") =>
        {
            Ok(Outcome::Changed)
        }
        Err(ApiError::Stopped) => Err(ApiError::Stopped),
        Err(error) if is_uncertain(&error) => Ok(Outcome::Unconfirmed),
        Err(error) => Err(error),
    }
}

/// Asks to be told when a title that someone else requested is there, or no longer. Saying it twice changes nothing.
pub fn follow(
    api: Api,
    memory: &RequestsMemory,
    arguments: &FollowArguments,
) -> Result<Followed, ApiError> {
    let viewer = memory.viewer(arguments.viewer)?;
    let title = TitleId {
        media_type: arguments.media_type.clone(),
        tmdb_id: arguments.id,
    };
    let write = Write::Follow(title);
    let Some(_under_way) = viewer.begin(write, |state| state.features().follow)? else {
        return Ok(Followed {
            outcome: Outcome::NotSent,
            request: None,
        });
    };
    let media_type = encoded(&arguments.media_type);
    let path = format!("/api/v2/requests/follows/{media_type}/{}", arguments.id);
    let request = if arguments.on {
        let answer = api.put_bytes(&path, b"");
        viewer.check()?;
        Some(FollowState::read(&answer?)?)
    } else {
        let answer = api.delete(&path);
        viewer.check()?;
        answer?;
        None
    };
    Ok(Followed {
        outcome: Outcome::Done,
        request,
    })
}

/// Sends a request at most once. The outer error: nothing was sent.
fn send_once(
    api: Api,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<Result<Vec<u8>, ApiError>, ApiError> {
    if api.stop.is_stopped() {
        return Err(ApiError::Stopped);
    }
    Ok(api.ask(&Rules::ONCE, method, path, &[], body))
}

/// Notes the request the server answered with. `hold` notes that it may have acted without saying so.
fn confirmed(
    viewer: &Viewer,
    sent: Result<Vec<u8>, ApiError>,
    hold: impl FnOnce(&mut State),
) -> Result<Outcome, ApiError> {
    let request = sent.and_then(|body| {
        let request: MediaRequest = read_answer(&body)?;
        OwnRequest::of(request).ok_or(ApiError::Invalid(
            "The server returned an incomplete request response.",
        ))
    });
    let mut state = viewer.state()?;
    match request {
        Ok(request) => {
            state.confirm(request);
            Ok(Outcome::Done)
        }
        Err(error) if is_uncertain(&error) => {
            hold(&mut state);
            match error {
                ApiError::Stopped => Err(error),
                _ => Ok(Outcome::Unconfirmed),
            }
        }
        Err(error) => Err(error),
    }
}

/// `RequestsFeed.IsUncertain`, for a request that was sent: the server may have acted, unless it said no or was never
/// reached.
fn is_uncertain(error: &ApiError) -> bool {
    match error {
        ApiError::Refused(refusal) => {
            let kind = refusal.problem.kind.as_deref();
            // Between Bale and the server something gave up waiting; the server itself names the problem.
            matches!(refusal.status, 502..=504) && kind.is_none_or(str::is_empty)
        }
        ApiError::NoAnswer(failure) => !matches!(
            failure,
            Failure::HostNotFound | Failure::Refused | Failure::Unreachable
        ),
        ApiError::Stopped | ApiError::Unreadable | ApiError::Invalid(_) | ApiError::OtherQuery => {
            true
        }
    }
}

/// The name at the end of a problem's type, which is an address or a URN.
fn problem_code(problem: &Problem) -> Option<&str> {
    problem.kind.as_deref()?.rsplit(['/', ':']).next()
}

impl FollowState {
    fn read(answer: &[u8]) -> Result<Self, ApiError> {
        let RequestState {
            state,
            status,
            reason,
            requestable,
            requested_by_viewer,
            request_id,
            following,
        } = read_answer(answer)?;
        Ok(Self {
            state,
            status,
            reason,
            requestable,
            requested_by_viewer,
            request_id,
            following: following.ok_or(ApiError::Invalid(
                "The server returned an incomplete follow response.",
            ))?,
        })
    }
}

#[cfg(test)]
mod tests;
