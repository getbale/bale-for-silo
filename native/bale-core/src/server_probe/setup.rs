//! What to do with an address that somebody typed or chose from the network (ApiV2Probe.kt, TvServerSetupViewModel.kt).

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{IDENTITY, INFO, Reply, ask, document, facts, good, is_v2, text};
use crate::api::{Api, ApiError, Rules};
use crate::http_request::{Failure, Response};

/// The problem the server's port for Jellyfin's apps answers with, and what older servers say there only in Jellyfin's branding.
const JELLYFIN_PROBLEM: &str =
    "https://siloserver.org/docs/api/v2/problems/jellyfin_compat_endpoint";
const JELLYFIN_DISCLAIMER: &str = "Silo provides Jellyfin-compatible app support";

#[derive(Deserialize)]
pub struct SetupArguments {
    /// No other address is left to try.
    pub last: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct SetupAnswer {
    /// For the debug server.
    pub contract: Contract,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// What an address says of the API it has, or why it says nothing. The debug server shows these names.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Contract {
    V2,
    UpdateRequired,
    Connection,
    Timeout,
    Authentication,
    RateLimited,
    ServerError,
    MalformedResponse,
    UnexpectedStatus,
    JellyfinCompatEndpoint,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// `server_id`: as [`super::identity`] gives it.
    Ready {
        signup: bool,
        server_id: Option<String>,
    },
    /// A new server that has no accounts.
    NeedsSetup,
    /// A Silo server from before API v2.
    UpdateRequired,
    /// Silo's port for Jellyfin's apps.
    Jellyfin,
    /// No Silo server that can be used. The next address may be one.
    TryNext,
    /// The same for the last address. `detail`: what it said about itself.
    Unreachable { detail: Option<String> },
}

/// Asks one address, in the order of the official apps.
pub fn setup(api: Api, arguments: &SetupArguments) -> Result<SetupAnswer, ApiError> {
    let contract = contract(api)?;
    let outcome = match contract {
        Contract::UpdateRequired => Outcome::UpdateRequired,
        Contract::JellyfinCompatEndpoint => Outcome::Jellyfin,
        // An address that can say whether it is set up is a Silo server, whatever became of the first question.
        _ => readiness(api, arguments.last)?,
    };
    Ok(SetupAnswer { contract, outcome })
}

fn readiness(api: Api, last: bool) -> Result<Outcome, ApiError> {
    let reply = ask(api, &Rules::UNKNOWN_SERVER, "/api/v2/system/setup")?;
    if reply.as_ref().is_ok_and(is_jellyfin_problem) {
        return Ok(Outcome::Jellyfin);
    }
    let setup = good(&reply).map_or(Value::Null, document);
    Ok(match setup.get("needs_setup").and_then(Value::as_bool) {
        Some(true) => Outcome::NeedsSetup,
        Some(false) => {
            let signup = facts(api, &Rules::UNKNOWN_SERVER, "/api/v2/auth/signup")?;
            let identity = facts(api, &Rules::UNKNOWN_SERVER, IDENTITY)?;
            Outcome::Ready {
                signup: signup.get("enabled") == Some(&Value::Bool(true)),
                server_id: text(&identity, "server_id").map(str::to_owned),
            }
        }
        None if !last => Outcome::TryNext,
        None => Outcome::Unreachable {
            detail: refusal(&reply).and_then(|refusal| text(&refusal, "detail").map(str::to_owned)),
        },
    })
}

/// The JSON of an answer that isn't 2xx.
fn refusal(reply: &Reply) -> Option<Value> {
    if good(reply).is_some() {
        return None;
    }
    reply.as_ref().ok().map(document)
}

fn contract(api: Api) -> Result<Contract, ApiError> {
    let info = ask(api, &Rules::UNKNOWN_SERVER, INFO)?;
    let contract = classify(&info);
    let unknown = info.is_ok_and(|response| response.status == 404);
    if !unknown || contract == Contract::JellyfinCompatEndpoint {
        return Ok(contract);
    }
    let branding = ask(api, &Rules::UNKNOWN_SERVER, "/Branding/Configuration")?;
    if branding.as_ref().is_ok_and(is_jellyfin_branding) {
        return Ok(Contract::JellyfinCompatEndpoint);
    }
    // "Update the server" ends the set-up. Not on the word of an address that then can't say whether it is Jellyfin's.
    Ok(match (contract, branding) {
        (Contract::UpdateRequired, Err(failure)) => lost(failure),
        (Contract::UpdateRequired, Ok(response)) => match response.status {
            200 if response.truncated => Contract::MalformedResponse,
            408 => Contract::Timeout,
            status => failed(status).unwrap_or(contract),
        },
        _ => contract,
    })
}

fn classify(info: &Reply) -> Contract {
    let response = match info {
        Ok(response) => response,
        Err(failure) => return lost(*failure),
    };
    match response.status {
        404 if is_jellyfin_problem(response) => Contract::JellyfinCompatEndpoint,
        404 if is_unknown_to_go(response) => Contract::UpdateRequired,
        200 if is_v2(&document(response)) => Contract::V2,
        200 => Contract::MalformedResponse,
        status => failed(status).unwrap_or(Contract::UnexpectedStatus),
    }
}

/// The words of the server's own router for a path it doesn't have. A proxy has others.
fn is_unknown_to_go(response: &Response) -> bool {
    matches!(
        &response.body[..],
        b"404 page not found" | b"404 page not found\n"
    )
}

fn lost(failure: Failure) -> Contract {
    match failure {
        Failure::Timeout | Failure::ConnectTimeout => Contract::Timeout,
        _ => Contract::Connection,
    }
}

/// What a status says on its own.
fn failed(status: u16) -> Option<Contract> {
    match status {
        401 | 403 => Some(Contract::Authentication),
        429 => Some(Contract::RateLimited),
        500.. => Some(Contract::ServerError),
        _ => None,
    }
}

fn is_jellyfin_problem(response: &Response) -> bool {
    let is_problem = |media_type: &str| media_type.eq_ignore_ascii_case("application/problem+json");
    response.status == 404
        && response.media_type().is_some_and(is_problem)
        && text(&document(response), "type") == Some(JELLYFIN_PROBLEM)
}

fn is_jellyfin_branding(response: &Response) -> bool {
    response.status == 200
        && text(&document(response), "LoginDisclaimer")
            .is_some_and(|disclaimer| disclaimer.contains(JELLYFIN_DISCLAIMER))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Stop;
    use crate::test_http::{Reply as Sent, TestServer};
    use serde_json::json;

    const V2: &str = r#"{ "api_major": 2, "server_version": "2", "contract_digest": "test",
        "links": { "openapi": "/openapi", "capabilities": "/capabilities" } }"#;
    const GONE: &str = "404 page not found\n";

    fn reply(status: u16, media_type: &str, body: impl Into<Vec<u8>>) -> Sent {
        Sent::Full {
            status,
            headers: vec![("Content-Type".into(), media_type.into())],
            body: body.into(),
        }
    }

    fn json_reply(status: u16, body: impl Into<Vec<u8>>) -> Sent {
        let media_type = match status {
            200 => "application/json",
            _ => "application/problem+json; charset=utf-8",
        };
        reply(status, media_type, body)
    }

    /// What the check says of an address that answers so, and the paths it asked.
    fn check(
        last: bool,
        answer: impl Fn(&str) -> Sent + Send + Sync + 'static,
    ) -> (Value, Vec<String>) {
        let server = TestServer::start(move |request| answer(request.path()));
        let api = Api {
            server: &format!("{}/base", server.base),
            headers: &[],
            stop: &Stop::default(),
        };
        let answer = setup(api, &SetupArguments { last }).unwrap();
        let paths = server.requests().into_iter().map(|request| {
            let path = request.target.strip_prefix("/base").unwrap();
            path.rsplit('/').next().unwrap().to_owned()
        });
        (serde_json::to_value(answer).unwrap(), paths.collect())
    }

    #[test]
    fn a_server_that_is_ready_says_who_it_is_and_whether_it_takes_new_accounts() {
        for (signup, id) in [(true, Some("deployment")), (false, None)] {
            let (answer, asked) = check(false, move |path| match path {
                "/base/api/v2/system/info" => json_reply(200, V2),
                "/base/api/v2/system/setup" => json_reply(200, r#"{ "needs_setup": false }"#),
                "/base/api/v2/auth/signup" if signup => json_reply(200, r#"{ "enabled": true }"#),
                "/base/api/v2/system/identity" if id.is_some() => {
                    json_reply(200, r#"{ "server_id": "deployment" }"#)
                }
                _ => Sent::Drop,
            });
            let expected =
                json!({ "contract": "V2", "outcome": "ready", "signup": signup, "server_id": id });
            assert_eq!(answer, expected);
            // A question whose answer was lost was asked twice.
            let mut asked = asked;
            asked.dedup();
            assert_eq!(asked, ["info", "setup", "signup", "identity"]);
        }
    }

    #[test]
    fn a_server_without_accounts_is_found_even_when_its_first_answer_was_none() {
        for (info, contract) in [(200, "V2"), (503, "ServerError"), (404, "UnexpectedStatus")] {
            let (answer, asked) = check(false, move |path| match path {
                "/base/api/v2/system/info" => json_reply(info, V2),
                "/base/api/v2/system/setup" => json_reply(200, r#"{ "needs_setup": true }"#),
                _ => json_reply(404, "{}"),
            });
            assert_eq!(
                answer,
                json!({ "contract": contract, "outcome": "needs_setup" })
            );
            assert_eq!(asked.last().unwrap(), "setup");
        }
    }

    #[test]
    fn an_old_server_ends_the_set_up() {
        for body in ["404 page not found", GONE] {
            let (answer, asked) = check(false, move |path| match path {
                "/base/api/v2/system/info" => reply(404, "text/plain", body),
                _ => json_reply(404, "{}"),
            });
            assert_eq!(
                answer,
                json!({ "contract": "UpdateRequired", "outcome": "update_required" })
            );
            assert_eq!(asked, ["info", "Configuration"]);
        }
        for body in [
            "404 page not found\n\n",
            " 404 page not found",
            "<html>404</html>",
        ] {
            let (answer, asked) = check(false, move |_| reply(404, "text/plain", body));
            assert_eq!(
                answer,
                json!({ "contract": "UnexpectedStatus", "outcome": "try_next" })
            );
            assert_eq!(asked, ["info", "Configuration", "setup"]);
        }
    }

    #[test]
    fn the_port_for_jellyfins_apps_ends_the_set_up() {
        let problem = format!(r#"{{ "type": "{JELLYFIN_PROBLEM}" }}"#);
        let jellyfin = |contract| json!({ "contract": contract, "outcome": "jellyfin" });
        let expected = jellyfin("JellyfinCompatEndpoint");
        let says = problem.clone();
        let (answer, asked) = check(false, move |_| json_reply(404, says.clone()));
        assert_eq!((answer, asked), (expected.clone(), vec!["info".to_owned()]));

        let (answer, _) = check(false, move |path| match path {
            "/base/api/v2/system/info" => json_reply(200, V2),
            _ => json_reply(404, problem.clone()),
        });
        assert_eq!(answer, jellyfin("V2"));

        for info in [GONE, "<html>404</html>"] {
            let (answer, asked) = check(false, move |path| match path {
                "/base/Branding/Configuration" => {
                    let disclaimer = format!("{JELLYFIN_DISCLAIMER} for this server.");
                    json_reply(200, json!({ "LoginDisclaimer": disclaimer }).to_string())
                }
                _ => reply(404, "text/plain", info),
            });
            assert_eq!(answer, expected);
            assert_eq!(asked, ["info", "Configuration"]);
        }
    }

    #[test]
    fn the_last_address_says_why_it_is_none() {
        let long = format!(r#"{{ "detail": "{}" }}"#, "x".repeat(64 * 1024));
        for (status, media_type, body, contract, detail) in [
            (
                502,
                "application/json",
                r#"{ "detail": "Upstream is down" }"#.to_owned(),
                "ServerError",
                Some("Upstream is down"),
            ),
            (502, "text/html", "<html>".to_owned(), "ServerError", None),
            (502, "application/json", long, "ServerError", None),
            (
                403,
                "text/plain",
                r#"{ "detail": "Not here" }"#.to_owned(),
                "Authentication",
                Some("Not here"),
            ),
            (
                200,
                "application/json",
                r#"{ "detail": "Hello" }"#.to_owned(),
                "MalformedResponse",
                None,
            ),
            (
                200,
                "text/html",
                "<html>".to_owned(),
                "MalformedResponse",
                None,
            ),
        ] {
            for last in [false, true] {
                let body = body.clone();
                let (answer, asked) = check(last, move |_| reply(status, media_type, body.clone()));
                let expected = if last {
                    json!({ "contract": contract, "outcome": "unreachable", "detail": detail })
                } else {
                    json!({ "contract": contract, "outcome": "try_next" })
                };
                assert_eq!(answer, expected, "{status} {media_type}");
                assert_eq!(asked, ["info", "setup"]);
            }
        }
        let (answer, _) = check(true, |_| Sent::Drop);
        let expected =
            json!({ "contract": "Connection", "outcome": "unreachable", "detail": null });
        assert_eq!(answer, expected);
    }

    #[test]
    fn only_a_clear_answer_makes_a_server_an_old_one() {
        let long = "x".repeat(64 * 1024 + 1);
        for (status, body, contract) in [
            (200, "{}", "UpdateRequired"),
            (404, "{}", "UpdateRequired"),
            (200, &long, "MalformedResponse"),
            (401, "{}", "Authentication"),
            (403, "{}", "Authentication"),
            (408, "{}", "Timeout"),
            (429, "{}", "RateLimited"),
            (500, "{}", "ServerError"),
        ] {
            let body = body.to_owned();
            let (answer, _) = check(false, move |path| match path {
                "/base/api/v2/system/info" => reply(404, "text/plain", GONE),
                _ => json_reply(status, body.clone()),
            });
            assert_eq!(answer["contract"], contract, "{status}");
        }
        let (answer, _) = check(false, |path| match path {
            "/base/api/v2/system/info" => reply(404, "text/plain", GONE),
            _ => Sent::Drop,
        });
        assert_eq!(answer["contract"], "Connection");
    }

    #[test]
    fn a_failure_has_the_name_the_log_shows() {
        assert_eq!(classify(&Err(Failure::Timeout)), Contract::Timeout);
        assert_eq!(classify(&Err(Failure::Tls)), Contract::Connection);
        let answer = |status, body: &str, truncated| {
            Ok(Response {
                status,
                headers: Vec::new(),
                body: body.into(),
                truncated,
            })
        };
        for (status, contract) in [
            (201, Contract::UnexpectedStatus),
            (301, Contract::UnexpectedStatus),
            (400, Contract::UnexpectedStatus),
            (401, Contract::Authentication),
            (403, Contract::Authentication),
            (408, Contract::UnexpectedStatus),
            (429, Contract::RateLimited),
            (503, Contract::ServerError),
        ] {
            assert_eq!(classify(&answer(status, V2, false)), contract, "{status}");
        }
        assert_eq!(classify(&answer(200, V2, false)), Contract::V2);
        assert_eq!(
            classify(&answer(200, V2, true)),
            Contract::MalformedResponse
        );
    }
}
