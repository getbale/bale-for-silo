//! What each answer to a check of a PIN, a new profile, its change and its deletion comes to: every status with every kind
//! of body, redirects here and to another server, and odd fields. Recorded from the C# class that made these calls.

use std::sync::{Arc, Mutex};

use super::*;

#[derive(serde::Deserialize)]
struct Recorded {
    /// Status, content type and body.
    answers: Vec<(u16, Option<String>, String)>,
    outcomes: Vec<Outcome>,
    /// The call, its answer, what the redirected request gets, whether that is on another server, and the outcome.
    cases: Vec<(String, usize, Option<usize>, bool, usize)>,
}

#[derive(serde::Deserialize)]
struct Outcome {
    #[serde(default)]
    result: Value,
    #[serde(default)]
    failure: Value,
    requests: Vec<String>,
}

/// What a server says next, and where it sends on to.
#[derive(Clone, Default)]
struct Script {
    first: (u16, Option<String>, String),
    location: Option<String>,
    end: Option<(u16, Option<String>, String)>,
}

fn answer((status, kind, body): &(u16, Option<String>, String), location: Option<&str>) -> Reply {
    let mut headers = vec![("Retry-After".to_owned(), "0".to_owned())];
    headers.extend(
        kind.iter()
            .map(|kind| ("content-type".into(), kind.clone())),
    );
    headers.extend(location.map(|to| ("location".into(), to.to_owned())));
    Reply::Full {
        status: *status,
        headers,
        body: body.clone().into_bytes(),
    }
}

fn scripted(script: &Arc<Mutex<Script>>) -> TestServer {
    let script = Arc::clone(script);
    TestServer::start(move |request| {
        let script = script.lock().unwrap().clone();
        match script.end.filter(|_| request.path() == "/moved") {
            Some(end) => answer(&end, None),
            None => answer(&script.first, script.location.as_deref()),
        }
    })
}

fn run(name: &str, server: &str) -> Result<Value, ApiError> {
    let stop = Stop::default();
    let headers = [("Authorization".to_owned(), "Bearer a".to_owned())];
    let api = Api {
        server,
        headers: &headers,
        stop: &stop,
    };
    let body = r#"{"name":"Kids"}"#;
    match name {
        "profiles.verify_pin" => {
            let pin = json!({ "id": "p1", "pin": "1234" });
            json(profiles::verify_pin(api, &arguments(pin)))
        }
        "profiles.create" => json(profiles::create(api, &arguments(json!({ "body": body })))),
        "profiles.update" => {
            let change = json!({ "id": "p1", "body": body });
            json(profiles::update(api, &arguments(change)))
        }
        "profiles.delete" => json(profiles::delete(api, &arguments(json!({ "id": "p1" })))),
        _ => unreachable!("{name}"),
    }
}

fn without_nulls(mut value: Value) -> Value {
    if let Some(members) = value.as_object_mut() {
        members.retain(|_, member| !member.is_null());
    }
    value
}

/// The result and the failure, as they were recorded.
fn described(result: Result<Value, ApiError>) -> (Value, Value) {
    let refusal = match result {
        Ok(value) => return (without_nulls(value), Value::Null),
        Err(ApiError::NoAnswer(_)) => return (Value::Null, json!("lost")),
        Err(ApiError::Unreadable) => return (Value::Null, json!("unreadable")),
        Err(ApiError::Refused(refusal)) if refusal.unreadable => {
            return (Value::Null, json!("unreadable"));
        }
        Err(ApiError::Refused(refusal)) => refusal,
        Err(_) => unreachable!(),
    };
    let problem = refusal.problem;
    let failure = json!({ "response_status_code": refusal.status, "type": problem.kind,
        "title": problem.title, "detail": problem.detail });
    (Value::Null, without_nulls(failure))
}

fn lines(prefix: &str, requests: &[Request]) -> Vec<String> {
    let line = |request: &Request| {
        let body = String::from_utf8_lossy(&request.body);
        format!("{prefix}{} {} {body}", request.method, request.target)
    };
    requests.iter().map(line).collect()
}

#[test]
fn every_answer_is_taken_as_recorded() {
    let samples = include_str!("../../../tests/fixtures/profile-calls.json");
    let recorded: Recorded = serde_json::from_str(samples).unwrap();
    let script = Arc::new(Mutex::new(Script::default()));
    let (server, other) = (scripted(&script), scripted(&script));
    let (mut asked, mut asked_there) = (0, 0);
    for (name, first, end, elsewhere, outcome) in &recorded.cases {
        let location = match (end, elsewhere) {
            (None, _) => None,
            (Some(_), false) => Some("/moved?x=1".to_owned()),
            (Some(_), true) => Some(format!("{}/moved", other.base)),
        };
        *script.lock().unwrap() = Script {
            first: recorded.answers[*first].clone(),
            location,
            end: end.map(|end| recorded.answers[end].clone()),
        };
        let (result, failure) = described(run(name, &server.base));
        let about = format!("{name} {:?} {end:?} {elsewhere}", &recorded.answers[*first]);
        let expected = &recorded.outcomes[*outcome];
        // A new or changed profile that the server doesn't show is the household's failure, not this call's.
        let expected_failure = match &expected.failure {
            nothing if nothing == "nothing" => &Value::Null,
            failure => failure,
        };
        assert_eq!(
            (&result, &failure),
            (&expected.result, expected_failure),
            "{about}"
        );
        let mut requests = lines("", &server.requests()[asked..]);
        let there = lines("elsewhere ", &other.requests()[asked_there..]);
        (asked, asked_there) = (asked + requests.len(), asked_there + there.len());
        requests.extend(there);
        assert_eq!(requests, expected.requests, "{about}");
    }
}

/// Neither a busy server nor a connection that is lost after the request makes Bale send it again. On a connection that was
/// used before, a lost answer may only mean that the server had closed it meanwhile; other requests are sent again then.
#[test]
fn what_changes_a_profile_is_sent_once() {
    for name in ["profiles.create", "profiles.update", "profiles.delete"] {
        for used in [false, true] {
            for status in [Some(429), Some(502), Some(503), Some(504), None] {
                let server = TestServer::start(move |request| match status {
                    _ if request.method == "GET" => reply(200, "application/json", "{}"),
                    Some(status) => answer(&(status, None, "{}".to_owned()), None),
                    None => Reply::Drop,
                });
                if used {
                    assert!(call("profiles.list", &server.base).is_ok());
                }
                let failure = run(name, &server.base).unwrap_err();
                match status {
                    Some(status) => assert!(
                        matches!(&failure, ApiError::Refused(refusal) if refusal.status == status)
                    ),
                    None => assert!(matches!(failure, ApiError::NoAnswer(_))),
                }
                let sent = server.count(|request| request.method != "GET");
                assert_eq!(sent, 1, "{name} {used} {status:?}");
            }
        }
    }
}
