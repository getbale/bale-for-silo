//! Signing in with a code that somebody approves on a phone or computer. The sign-in page (native/bale-app) shows the code
//! and waits for the approval; so does the command-line tool (native/bale-cli).

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::ask;
use super::session::Tokens;
use crate::api::{Api, ApiError, Rules};
use crate::catalog::wire::{Moment, Wire};

/// What the server can do with a code.
#[derive(Serialize)]
pub struct Capability {
    pub state: Option<&'static str>,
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
    pub name: String,
    pub platform: String,
}

/// A code that waits for its approval.
#[derive(Default, Serialize)]
pub struct Code {
    /// What this device asks with. It is worth the login, unlike the code on the screen.
    pub device_code: Option<String>,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub verification_uri_complete: Option<String>,
    /// As the server wrote it.
    pub expires_at: Option<String>,
    pub expires_in: Option<i64>,
    pub interval: Option<i64>,
}

/// How long a code lasts when the server doesn't say, in seconds.
const USUAL_LIFE: i64 = 600;
/// How often to ask what became of it, likewise.
const USUAL_INTERVAL: u64 = 5;

impl Code {
    /// When nobody can approve it any more, in Unix seconds. `now`: the time at which the server gave it.
    pub fn ends_at(&self, now: i64) -> i64 {
        let said = self.expires_at.as_deref();
        match said.and_then(|time| Moment::text(time.into())) {
            Some(Moment::Instant(end)) => end,
            _ => now.saturating_add(self.expires_in.unwrap_or(USUAL_LIFE)),
        }
    }

    /// Seconds until the server may be asked what became of it.
    pub fn interval(&self) -> u64 {
        seconds(self.interval).unwrap_or(USUAL_INTERVAL)
    }
}

/// A time that isn't one counts as none.
fn seconds(said: Option<i64>) -> Option<u64> {
    said?.try_into().ok().filter(|seconds| *seconds > 0)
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
    pub code: String,
}

impl CodeArguments {
    fn body(&self) -> String {
        json!({ "device_code": self.code }).to_string()
    }
}

/// What became of a code.
#[derive(Default, Serialize)]
pub struct Poll {
    pub status: Option<&'static str>,
    pub opened: Option<bool>,
    /// Seconds until it may be asked again.
    pub poll_after: Option<i64>,
    /// The profile of whoever approved it, and the proof that its PIN was given.
    pub profile_id: Option<String>,
    pub profile_token: Option<String>,
    pub tokens: Option<Tokens>,
}

impl Poll {
    /// Seconds until the server may be asked again; None: as before.
    pub fn interval(&self) -> Option<u64> {
        seconds(self.poll_after)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_ends_when_the_server_says() {
        let code = |expires_at: Option<&str>, expires_in| Code {
            expires_at: expires_at.map(String::from),
            expires_in,
            ..Code::default()
        };
        let time = Some("2026-12-27T00:10:00Z");
        assert_eq!(code(time, Some(30)).ends_at(100), 1_798_330_200);
        // What can't be read counts as not said.
        assert_eq!(code(Some("soon"), Some(30)).ends_at(100), 130);
        assert_eq!(code(None, Some(30)).ends_at(100), 130);
        assert_eq!(code(None, None).ends_at(100), 700);
        assert_eq!(code(None, Some(i64::MAX)).ends_at(100), i64::MAX);
    }

    #[test]
    fn the_server_is_asked_as_often_as_it_says() {
        let code = |interval| Code {
            interval,
            ..Code::default()
        };
        assert_eq!(code(Some(2)).interval(), 2);
        for none in [None, Some(0), Some(-1)] {
            assert_eq!(code(none).interval(), 5, "{none:?}");
            let poll = Poll {
                poll_after: none,
                ..Poll::default()
            };
            assert_eq!(poll.interval(), None, "{none:?}");
        }
        let poll = Poll {
            poll_after: Some(9),
            ..Poll::default()
        };
        assert_eq!(poll.interval(), Some(9));
    }
}
