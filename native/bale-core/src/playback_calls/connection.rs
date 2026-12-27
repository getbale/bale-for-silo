//! How fast this server reaches the console (connection_speed_v1), and what the server is told about it. None of it
//! decides whether a play goes on: C# takes a refusal of these for an answer.

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::api::{Answer, Api, ApiError, Rules};
use crate::http::{retry_after_ms, since_1970};
use crate::http_redirect::is_same_server;
use crate::http_request::{self, Request};
use crate::speed_test::SpeedTest;

/// A probe that sends nothing for so long measures nothing.
pub(super) const FIRST_BYTE_MS: u64 = 10_000;

/// What the server knows of this connection, in its own words: C# reads them strictly (`ConnectionStateV2`).
pub fn state(api: Api) -> Result<Box<RawValue>, ApiError> {
    raw(&api.get_bytes("/api/v2/playback/connection", &[])?)
}

fn raw(json: &[u8]) -> Result<Box<RawValue>, ApiError> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    serde_json::from_slice(json).map_err(|_| ApiError::Unreadable)
}

#[derive(Deserialize)]
pub struct SpeedTestArguments {
    /// The probe's address, with the size of the answer that is wanted.
    address: String,
    quick: bool,
    target_kbps: Option<i32>,
}

#[derive(Serialize)]
pub struct SpeedTestAnswer {
    /// What was measured (speed_test.rs). None when the server is too busy for a test.
    report: Option<Box<RawValue>>,
    /// How long the server then wants to be left alone, if it says so.
    retry_after_ms: Option<i64>,
}

/// Downloads the probe and counts its bytes. A busy server isn't asked again, and a redirect is not followed.
pub fn speed_test(api: Api, arguments: &SpeedTestArguments) -> Result<SpeedTestAnswer, ApiError> {
    // The request carries the login.
    if !is_same_server(api.server, &arguments.address) {
        return Err(ApiError::Invalid("The speed test is not on this server."));
    }
    let mut headers = api.headers.to_vec();
    headers.extend(
        [
            ("Accept", "application/json"),
            ("Cache-Control", "no-store, no-cache"),
            ("Accept-Encoding", "identity"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned())),
    );
    let request = Request {
        method: "GET".into(),
        url: arguments.address.clone(),
        headers,
        // The test has its own limits, and keeps nothing of what it downloads.
        timeout_ms: 0,
        max_body: 0,
        truncate: false,
        speed_test: Some(SpeedTest {
            quick: arguments.quick,
            target_kbps: arguments.target_kbps,
            first_byte_ms: FIRST_BYTE_MS,
        }),
        once: true,
    };
    let response = http_request::execute(request, b"", api.stop.flag())?;
    match response.status {
        200..=299 => Ok(SpeedTestAnswer {
            report: Some(raw(&response.body)?),
            retry_after_ms: None,
        }),
        429 => {
            let wait = response.header("retry-after");
            Ok(SpeedTestAnswer {
                report: None,
                retry_after_ms: wait.and_then(|wait| retry_after_ms(wait, since_1970())),
            })
        }
        _ => {
            let answer = Answer {
                response,
                same_server: true,
                stayed_busy: false,
            };
            Err(ApiError::Refused(answer.refusal()))
        }
    }
}

#[derive(Deserialize)]
pub struct ReportArguments {
    /// JSON.
    body: String,
}

impl ReportArguments {
    pub fn new(body: String) -> Self {
        ReportArguments { body }
    }
}

/// Tells the server what a test measured.
pub fn report_speed(api: Api, arguments: &ReportArguments) -> Result<(), ApiError> {
    let path = "/api/v2/playback/bandwidth-probe/results";
    api.post_bytes(path, &[], arguments.body.as_bytes())
        .map(drop)
}

/// Has the server forget the limit it learned from earlier plays.
pub fn reset_limit(api: Api) -> Result<(), ApiError> {
    api.delete("/api/v2/playback/connection/learned-limit")
}

/// Tells the server how a plan went (player_session/plan_summary.rs). Sent once: a busy server drops it.
pub fn report_route(api: Api, arguments: &ReportArguments) -> Result<(), ApiError> {
    let (path, body) = ("/api/v2/playback/route-events", arguments.body.as_bytes());
    api.ask(&Rules::ONCE, "POST", path, &[], body).map(drop)
}
