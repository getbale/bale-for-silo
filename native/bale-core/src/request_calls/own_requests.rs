//! The viewer's own requests, and the read of their whole list.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use super::answers;
use super::memory::{TitleId, Viewer};
use crate::api::{Api, ApiError};
use crate::catalog::wire::Stamp;
use crate::catalog::wire::requests::{MediaRequest, OwnRequests, RequestTarget};
use crate::page_calls::read_answer;
use crate::request_presentation::{Progress, Record, Target, record_progress};

const PAGE_LENGTH: &str = "50";
const MOST_PAGES: usize = 100;

/// A request of the viewer's own, with everything the rules need of one.
#[derive(Debug)]
pub struct OwnRequest {
    /// Its `id` is there.
    pub record: Record,
    pub progress: Progress,
    pub title: TitleId,
    pub name: Option<String>,
    pub year: Option<i64>,
    pub overview: Option<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub library_content_id: Option<String>,
    pub created_at: Option<Stamp>,
    pub updated_at: Option<Stamp>,
}

impl OwnRequest {
    /// None for a record that doesn't say which request it is, for what, or how it stands.
    pub fn of(request: MediaRequest) -> Option<Self> {
        let known = |text: Option<String>| text.filter(|text| !text.is_empty());
        let media_type = known(request.media_type)?;
        let record = Record {
            id: Some(known(request.id)?),
            media_type: Some(media_type.clone()),
            state: request.state,
            status: Some(request.status?),
            outcome: Some(request.outcome?),
            outcome_reason: request.outcome_reason,
            last_error: request.last_error,
            targets: request.targets.map(|targets| {
                let targets = targets.0.into_iter();
                targets.map(target).collect()
            }),
        };
        Some(Self {
            progress: record_progress(&record),
            record,
            title: TitleId {
                media_type,
                tmdb_id: request.tmdb_id.filter(|&id| id > 0)?,
            },
            name: request.title,
            year: request.year,
            overview: request.overview,
            poster_path: request.poster_path,
            backdrop_path: request.backdrop_path,
            library_content_id: request.library_content_id,
            created_at: request.created_at,
            updated_at: request.updated_at,
        })
    }

    pub fn id(&self) -> &str {
        self.record.id.as_deref().unwrap_or_default()
    }

    pub fn is_active(&self) -> bool {
        self.record.outcome.as_deref() == Some("active")
    }

    /// Greatest for the one that stands for its title: an active request, else the newest.
    pub fn rank(&self) -> (bool, Option<i64>) {
        (self.is_active(), self.created())
    }

    /// Ticks since 1970.
    pub fn created(&self) -> Option<i64> {
        self.created_at.as_ref().map(Stamp::instant)
    }
}

fn target(target: RequestTarget) -> Target {
    Target {
        quality: target.quality,
        status: target.status,
    }
}

/// The viewer's requests: what the memory has while that counts and `force` isn't set, else the server's list, read to
/// its end.
pub fn own_requests(
    api: Api,
    viewer: &Viewer,
    force: bool,
) -> Result<Vec<Arc<OwnRequest>>, ApiError> {
    let writes = {
        let state = viewer.state()?;
        if !force && state.list_counts(Instant::now()) {
            return Ok(state.own().to_vec());
        }
        state.writes()
    };
    let list = read_list(api, viewer)?;
    let mut state = viewer.state()?;
    state.keep_list(list, writes, Instant::now());
    Ok(state.own().to_vec())
}

fn read_list(api: Api, viewer: &Viewer) -> Result<Vec<Arc<OwnRequest>>, ApiError> {
    const INCOMPLETE: ApiError =
        ApiError::Invalid("The server returned an incomplete request list.");
    let mut list = Vec::new();
    let mut seen = HashSet::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MOST_PAGES {
        viewer.check()?;
        let mut query: Vec<_> = cursor.iter().map(|at| ("cursor", at.as_str())).collect();
        query.push(("limit", PAGE_LENGTH));
        let answer = answers::read(api, "/api/v2/requests/mine", &query)?;
        let answer: OwnRequests = read_answer(&answer)?;
        let (Some(items), Some(page)) = (answer.items, answer.page) else {
            return Err(INCOMPLETE);
        };
        let has_more = page.has_more.ok_or(INCOMPLETE)?;
        for request in items.0 {
            list.push(Arc::new(OwnRequest::of(request).ok_or(INCOMPLETE)?));
        }
        if !has_more {
            return Ok(list);
        }
        // The same place again would never end.
        let next = page.next_cursor.filter(|next| !next.is_empty());
        cursor = next.filter(|next| seen.insert(next.clone()));
        if cursor.is_none() {
            return Err(ApiError::Invalid(
                "The server returned invalid request pagination.",
            ));
        }
    }
    Err(ApiError::Invalid(
        "The request list exceeded the page limit.",
    ))
}
