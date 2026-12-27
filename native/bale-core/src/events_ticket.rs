//! The ticket of Home's events socket (docs/realtime-api.md, "Session-bound socket handshake"). It is a credential: it stays out of log lines, `Debug` texts and errors.

use serde_json::Value;

use crate::api::{Api, ApiError};
use crate::home_events::Ticket;
use crate::http::{retry_after_ms, since_1970};

const PATH: &str = "/api/v2/events/ws-ticket";

/// What the server answered. A refusal is an answer too: the subscription backs off by itself, by the status and the wait
/// the server asks for (home_events.rs).
#[derive(Default)]
pub struct Mint {
    pub ticket: Option<Ticket>,
    /// None: no answer.
    pub status: Option<u16>,
    pub retry_after_ms: Option<i64>,
}

/// Asks once: a repeat would mint a second ticket, or hide from the subscription that the server is busy.
pub fn mint(api: Api) -> Result<Mint, ApiError> {
    let answer = api.post_once(PATH)?;
    let is_refused = !(200..300).contains(&answer.status);
    let has_ticket = !is_refused && !answer.body.is_empty();
    let wait = answer.header("retry-after").filter(|_| is_refused);
    Ok(Mint {
        ticket: has_ticket.then(|| read(&answer.body)).transpose()?,
        status: Some(answer.status),
        retry_after_ms: wait.and_then(|value| retry_after_ms(value, since_1970())),
    })
}

fn read(body: &[u8]) -> Result<Ticket, ApiError> {
    let answer: Value = serde_json::from_slice(body).map_err(|_| ApiError::Unreadable)?;
    let text = |name| Some(answer.get(name)?.as_str()?.to_owned());
    let number = |name| answer.get(name)?.as_i64();
    Ok(Ticket {
        ticket: text("ticket"),
        expires_in: number("expires_in"),
        max_connection_seconds: number("max_connection_seconds"),
        protocol: text("protocol"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Stop;
    use crate::test_http::{Reply, TestServer};
    use serde_json::json;

    fn answered(status: u16, headers: &[(&str, &str)], body: &str) -> Reply {
        Reply::Full {
            status,
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: body.as_bytes().to_vec(),
        }
    }

    /// What one mint says, and how many requests it took.
    fn mint_of(
        reply: impl Fn() -> Reply + Send + Sync + 'static,
    ) -> (Result<Value, ApiError>, usize) {
        let server = TestServer::start(move |_| reply());
        let api = Api {
            server: &server.base,
            headers: &[],
            stop: &Stop::default(),
        };
        let answer = mint(api).map(|mint| {
            let ticket = mint.ticket.map(|ticket| {
                json!({ "ticket": ticket.ticket, "expires_in": ticket.expires_in,
                "max_connection_seconds": ticket.max_connection_seconds, "protocol": ticket.protocol })
            });
            json!({ "ticket": ticket, "status": mint.status, "retry_after_ms": mint.retry_after_ms })
        });
        let requests = server.requests();
        assert!(
            requests
                .iter()
                .all(|request| request.method == "POST" && request.target == PATH)
        );
        (answer, requests.len())
    }

    #[test]
    fn a_ticket_is_handed_on_with_what_it_says_about_itself() {
        let body = r#"{"ticket":"t","expires_in":30,"max_connection_seconds":300,"protocol":"p","new":[1]}"#;
        let (answer, requests) = mint_of(move || answered(200, &[], body));
        let ticket = json!({ "ticket": "t", "expires_in": 30, "max_connection_seconds": 300, "protocol": "p" });
        assert_eq!(
            answer.unwrap(),
            json!({ "ticket": ticket, "status": 200, "retry_after_ms": null })
        );
        assert_eq!(requests, 1);
    }

    #[test]
    fn an_answer_without_a_ticket_says_so() {
        let empty = json!({ "ticket": null, "expires_in": null, "max_connection_seconds": null, "protocol": null });
        for body in [
            "{}",
            "null",
            r#"{"ticket":7,"expires_in":"30","protocol":null}"#,
        ] {
            let (answer, _) = mint_of(move || answered(200, &[], body));
            assert_eq!(answer.unwrap()["ticket"], empty, "{body}");
        }
        let (answer, _) = mint_of(|| answered(200, &[("Retry-After", "5")], ""));
        assert_eq!(
            answer.unwrap(),
            json!({ "ticket": null, "status": 200, "retry_after_ms": null })
        );
        let (answer, _) = mint_of(|| answered(200, &[], "<html>"));
        assert!(matches!(answer, Err(ApiError::Unreadable)));
    }

    #[test]
    fn a_refusal_is_an_answer_and_is_not_asked_again() {
        for (status, header, wait) in [
            (429, Some("5"), json!(5000)),
            (503, Some("0"), json!(0)),
            (504, None, Value::Null),
            (403, None, Value::Null),
        ] {
            let (answer, requests) = mint_of(move || {
                let headers = header.map(|value| ("Retry-After", value));
                answered(status, headers.as_slice(), "{}")
            });
            assert_eq!(
                answer.unwrap(),
                json!({ "ticket": null, "status": status, "retry_after_ms": wait })
            );
            assert_eq!(requests, 1);
        }
    }

    #[test]
    fn a_refused_login_and_a_lost_connection_end_the_call_after_one_request() {
        let (answer, requests) = mint_of(|| answered(401, &[], "{}"));
        assert!(answer.unwrap_err().is_login_rejected());
        assert_eq!(requests, 1);
        let (answer, requests) = mint_of(|| Reply::Drop);
        assert!(matches!(answer, Err(ApiError::NoAnswer(_))));
        assert_eq!(requests, 1);
    }
}
