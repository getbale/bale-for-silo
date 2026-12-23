//! Signing in with a code that somebody approves on a phone or computer. C# shows the code and waits for the approval
//! (`DeviceLoginFlow`).

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::ask;
use super::session::Tokens;
use crate::api::{Api, ApiError, Rules};

/// What the server can do with a code.
#[derive(Serialize)]
pub struct Capability {
    state: Option<&'static str>,
    /// It can be withdrawn.
    cancel: Option<bool>,
    /// The server says when somebody opened its link.
    opened_signal: Option<bool>,
}

pub fn capability(api: Api) -> Result<Option<Capability>, ApiError> {
    let problems = [400, 406, 412, 422, 500];
    let path = "/api/v2/auth/device/capability";
    let answer = ask(api, &Rules::USUAL, "GET", path, b"", &problems)?;
    let states = ["available", "disabled", "not_configured", "unsupported"];
    Ok(answer.map(|answer| Capability {
        state: answer.one_of("state", &states),
        cancel: answer.get("cancel"),
        opened_signal: answer.get("opened_signal"),
    }))
}

#[derive(Deserialize)]
pub struct StartArguments {
    name: String,
    platform: String,
}

/// A code that waits for its approval.
#[derive(Serialize)]
pub struct Code {
    /// What this device asks with. It is worth the login, unlike the code on the screen.
    device_code: Option<String>,
    user_code: Option<String>,
    verification_uri: Option<String>,
    verification_uri_complete: Option<String>,
    /// As the server wrote it.
    expires_at: Option<String>,
    expires_in: Option<i64>,
    interval: Option<i64>,
}

pub fn start(api: Api, arguments: &StartArguments) -> Result<Option<Code>, ApiError> {
    let body = json!({ "device_name": arguments.name, "device_platform": arguments.platform });
    let body = body.to_string();
    let problems = [400, 406, 408, 413, 415, 422, 429, 500, 503];
    let path = "/api/v2/auth/device/start";
    let answer = ask(api, &Rules::USUAL, "POST", path, body.as_bytes(), &problems)?;
    Ok(answer.map(|answer| Code {
        device_code: answer.get("device_code"),
        user_code: answer.get("user_code"),
        verification_uri: answer.get("verification_uri"),
        verification_uri_complete: answer.get("verification_uri_complete"),
        expires_at: answer.get("expires_at"),
        expires_in: answer.get("expires_in"),
        interval: answer.get("interval"),
    }))
}

#[derive(Deserialize)]
pub struct CodeArguments {
    /// The `device_code`.
    code: String,
}

impl CodeArguments {
    fn body(&self) -> String {
        json!({ "device_code": self.code }).to_string()
    }
}

/// What became of a code.
#[derive(Serialize)]
pub struct Poll {
    status: Option<&'static str>,
    opened: Option<bool>,
    /// Seconds until it may be asked again.
    poll_after: Option<i64>,
    /// The profile of whoever approved it, and the proof that its PIN was given.
    profile_id: Option<String>,
    profile_token: Option<String>,
    tokens: Option<Tokens>,
}

pub fn poll(api: Api, arguments: &CodeArguments) -> Result<Option<Poll>, ApiError> {
    let body = arguments.body();
    let problems = [400, 403, 404, 406, 408, 413, 415, 422, 429, 500, 503];
    let path = "/api/v2/auth/device/poll";
    let answer = ask(api, &Rules::USUAL, "POST", path, body.as_bytes(), &problems)?;
    let statuses = [
        "pending", "approved", "denied", "consumed", "canceled", "expired",
    ];
    Ok(answer.map(|answer| Poll {
        status: answer.one_of("status", &statuses),
        opened: answer.get("opened"),
        poll_after: answer.get("poll_after"),
        profile_id: answer.get("profile_id"),
        profile_token: answer.get("profile_token"),
        tokens: answer.object("tokens").as_ref().map(Tokens::with_account),
    }))
}

/// Withdraws a code, so that nobody can approve it later.
pub fn cancel(api: Api, arguments: &CodeArguments) -> Result<(), ApiError> {
    let body = arguments.body();
    let problems = [400, 404, 406, 408, 413, 415, 422, 429, 500, 503];
    let path = "/api/v2/auth/device/cancel";
    ask(api, &Rules::USUAL, "POST", path, body.as_bytes(), &problems)?;
    Ok(())
}
