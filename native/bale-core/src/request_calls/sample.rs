//! The sample page (`POST /show/requests-sample`): the list with built-in requests and titles, for servers without
//! Requests. Its memory is its own, so it offers what a page of a real server would; the page sends nothing of it. And what
//! a made-up search finds to request (`POST /show/search-request/…`).

use std::sync::Arc;
use std::time::Instant;

use serde_json::json;

use super::card::RequestCard;
use super::list::{RequestList, RequestRow};
use super::memory::{Features, RequestsMemory};
use super::own_requests::OwnRequest;
use super::search::{FoundTitles, found};
use crate::api::ApiError;
use crate::catalog::wire::requests::{MediaRequest, RequestResult, RequestState};
use crate::page_calls::read_answer;

pub fn sample() -> Result<RequestList, ApiError> {
    let own = own_requests();
    let memory = RequestsMemory::default();
    let viewer = memory.viewer(0)?;
    let mut state = viewer.state()?;
    state.set_features(Features {
        enabled: true,
        follow: false,
        remove: true,
    });
    let requests = own.iter().map(|(_, own)| Arc::clone(own)).collect();
    let writes = state.writes();
    state.keep_list(requests, writes, Instant::now());
    drop(state);

    let own = own.iter().map(|(key, own)| RequestCard {
        key: (*key).into(),
        ..RequestCard::of_own(own)
    });
    let rows = vec![
        RequestRow {
            key: "sample-mine".into(),
            title: "My Requests".into(),
            cards: own.collect(),
        },
        RequestRow {
            key: "sample-trending".into(),
            title: "Trending".into(),
            cards: titles(),
        },
    ];
    Ok(RequestList::new(viewer, rows))
}

/// All of a search that finds 16 titles, two of which are requested.
pub fn sample_search() -> Result<FoundTitles, ApiError> {
    let results = (1..=16).map(|number| {
        let state = match number {
            2 => Some("pending"),
            5 => Some("processing"),
            _ => None,
        };
        let title = match number {
            4 => "Sample Title With a Name That Is Longer Than Its Card".to_owned(),
            _ => format!("Sample Wanted {number}"),
        };
        json!({
            "media_type": if number % 3 == 0 { "series" } else { "movie" }, "tmdb_id": number, "title": title,
            "year": 2000 + number, "availability": "unavailable",
            "request": { "state": state, "requestable": state.is_none(), "requested_by_viewer": state.is_some() },
        })
    });
    let answer = json!({ "total_pages": 1, "results": results.collect::<Vec<_>>() });
    let answer = read_answer(answer.to_string().as_bytes())?;
    let viewer = RequestsMemory::default().viewer(0)?;
    found(viewer, 0, 1, answer)
}

/// One of every kind, each with its card's key.
fn own_requests() -> Vec<(&'static str, Arc<OwnRequest>)> {
    let own = |key, title: &str, year, kind: &str, state: &str, status: &str, outcome: &str| {
        let request = MediaRequest {
            id: Some(format!("sample-{key}")),
            tmdb_id: Some(1),
            title: Some(title.into()),
            year: Some(year),
            overview: Some("A sample request drawn from built-in data.".into()),
            media_type: Some(kind.into()),
            state: Some(state.into()),
            status: Some(status.into()),
            outcome: Some(outcome.into()),
            last_error: (state == "failed").then(|| "not_found".into()),
            ..MediaRequest::default()
        };
        Some((key, Arc::new(OwnRequest::of(request)?)))
    };
    let requests = [
        own(
            "p1",
            "Sample Pending Movie",
            2024,
            "movie",
            "pending",
            "pending",
            "active",
        ),
        own(
            "d1",
            "Sample Downloading Series",
            2023,
            "series",
            "processing",
            "downloading",
            "active",
        ),
        own(
            "f1",
            "Sample Failed Movie",
            2022,
            "movie",
            "failed",
            "failed",
            "failed",
        ),
        own(
            "a1",
            "Sample Library Movie",
            2021,
            "movie",
            "available",
            "completed",
            "active",
        ),
        own(
            "x1",
            "Sample Declined Series",
            2020,
            "series",
            "declined",
            "declined",
            "declined",
        ),
    ];
    requests.into_iter().flatten().collect()
}

fn titles() -> Vec<RequestCard> {
    let title = |key: &str, title: &str, year, kind: &str, state: Option<&str>| RequestCard {
        key: key.into(),
        ..RequestCard::of_result(&RequestResult {
            media_type: Some(kind.into()),
            title: Some(title.into()),
            year: Some(year),
            overview: Some("A sample title from built-in data.".into()),
            request: Some(RequestState {
                state: state.map(str::to_owned),
                requestable: Some(true),
                ..RequestState::default()
            }),
            ..RequestResult::default()
        })
    };
    vec![
        title("t1", "Sample Trending One", 2025, "movie", None),
        title("t2", "Sample Trending Two", 2025, "series", Some("pending")),
        title(
            "t3",
            "Sample Trending Three",
            2024,
            "movie",
            Some("processing"),
        ),
        title(
            "t4",
            "Sample Trending Four",
            2024,
            "movie",
            Some("available"),
        ),
    ]
}
