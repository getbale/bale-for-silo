//! A play on the server: whether it may start, its plans, and what the server hears about its progress and its end.
//!
//! The requests that change something are sent once (`Rules::ONCE`): the server may have done what they ask for although
//! its answer got lost.

use serde::{Deserialize, Serialize};

use super::ask;
use crate::api::answer::{Document, EVERY_FAILURE};
use crate::api::{Api, ApiError, Rules, encoded};
use crate::playback_plan::PlaybackDecision;

/// What the server offers this profile's player.
#[derive(Serialize)]
pub struct Capabilities {
    allowed: Option<bool>,
    state: Option<&'static str>,
    protocol_versions: Option<Vec<Option<i64>>>,
    features: Option<Vec<Option<String>>>,
    pub installation_id: Option<String>,
    /// The speed test's address and conditions (`ConnectionSpeedSchedule`).
    bandwidth_probe_url: Option<String>,
    bandwidth_probe_automatic: Option<bool>,
    bandwidth_probe_target_kbps: Option<i64>,
    bandwidth_probe_max_age_seconds: Option<i64>,
}

pub fn capabilities(api: Api) -> Result<Option<Capabilities>, ApiError> {
    let problems = [400, 401, 403, 404, 406, 412, 422, 429, 500, 503];
    let path = "/api/v2/playback/capabilities";
    let answer: Option<Document> = ask(api, &Rules::USUAL, "GET", path, b"", &problems)?;
    let states = ["available", "disabled", "not_configured", "unsupported"];
    Ok(answer.map(|answer| Capabilities {
        allowed: answer.get("allowed"),
        state: answer.one_of("state", &states),
        protocol_versions: answer.get("protocol_versions"),
        features: answer.texts("features"),
        installation_id: answer.get("installation_id"),
        bandwidth_probe_url: answer.get("bandwidth_probe_url"),
        bandwidth_probe_automatic: answer.get("bandwidth_probe_automatic"),
        bandwidth_probe_target_kbps: answer.get("bandwidth_probe_target_kbps"),
        bandwidth_probe_max_age_seconds: answer.get("bandwidth_probe_max_age_seconds"),
    }))
}

#[derive(Deserialize)]
pub struct StartArguments {
    /// JSON.
    body: String,
}

/// Also after a refused login the request is not sent again: the reporter asks without a renewal.
pub fn start(api: Api, arguments: &StartArguments) -> Result<Option<PlaybackDecision>, ApiError> {
    let (path, body) = ("/api/v2/playback/start", arguments.body.as_bytes());
    ask(api, &Rules::ONCE, "POST", path, body, &EVERY_FAILURE)
}

#[derive(Deserialize)]
pub struct SessionArguments {
    /// The id the server gave the play.
    session: String,
    /// JSON.
    body: String,
}

impl SessionArguments {
    pub fn new(session: String, body: String) -> Self {
        SessionArguments { session, body }
    }

    fn path(&self) -> String {
        format!("/api/v2/playback/{}", encoded(&self.session))
    }
}

/// As [`start`], for a play that goes on with another plan.
pub fn replan(
    api: Api,
    arguments: &SessionArguments,
) -> Result<Option<PlaybackDecision>, ApiError> {
    let path = arguments.path() + "/replan";
    let body = arguments.body.as_bytes();
    ask(api, &Rules::ONCE, "POST", &path, body, &EVERY_FAILURE)
}

/// The server's word that it took a report.
#[derive(Serialize)]
pub struct Receipt {
    pub outcome: Option<String>,
    pub stop_id: Option<String>,
    pub accepted: Option<Accepted>,
}

/// The report that counts, which may be a later one than this request's.
#[derive(Serialize)]
pub struct Accepted {
    pub sequence: Option<i64>,
    pub position: Option<f64>,
    pub is_paused: Option<bool>,
}

impl From<Document> for Receipt {
    fn from(answer: Document) -> Self {
        let accepted = answer.object("accepted");
        Receipt {
            outcome: answer.get("outcome"),
            stop_id: answer.get("stop_id"),
            accepted: accepted.map(|accepted| Accepted {
                sequence: accepted.get("sequence"),
                position: accepted.get("position"),
                is_paused: accepted.get("is_paused"),
            }),
        }
    }
}

/// openapi.json lists no 410 here, but the server ends a play with one (`PlaybackServerEnds`).
pub fn progress(api: Api, arguments: &SessionArguments) -> Result<Option<Receipt>, ApiError> {
    let path = arguments.path() + "/progress";
    let body = arguments.body.as_bytes();
    let answer: Option<Document> = ask(api, &Rules::ONCE, "POST", &path, body, &EVERY_FAILURE)?;
    Ok(answer.map(Receipt::from))
}

/// Also after a refused login the request is not sent again: the reporter asks without a renewal.
pub fn stop(api: Api, arguments: &SessionArguments) -> Result<Option<Receipt>, ApiError> {
    let problems = [
        400, 401, 403, 404, 406, 408, 409, 413, 415, 422, 429, 500, 503,
    ];
    let (path, body) = (arguments.path(), arguments.body.as_bytes());
    let answer: Option<Document> = ask(api, &Rules::ONCE, "DELETE", &path, body, &problems)?;
    Ok(answer.map(Receipt::from))
}
