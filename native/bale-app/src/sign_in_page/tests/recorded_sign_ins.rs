//! What each answer to the question how to sign in, and to a name and a password, comes to: every status with every kind of
//! body, redirects here and to another server, a lost connection, and odd fields. Recorded from the app's first version.

use std::collections::BTreeMap;

use bale_core::account_calls::sign_in::{PasswordArguments, SignInOptions};
use bale_core::api::{Api, Stop};
use bale_core::session_memory::Memory;
use bale_core::test_http::{Reply, Request as Sent, TestServer};

use super::*;
use crate::page::Call as _;
use crate::sign_in_page::code::options_of;
use crate::sign_in_page::password::login_of;

const USERNAME: &str = " viewer é ";
const PASSWORD: &str = " s3cret \"<😀>\" ";

/// Status (0: the connection ends), content type and body.
type Recorded = (u16, Option<String>, String);

/// The call, its answer, what waits where a redirect leads, whether that is on another server, and the outcome.
type Case = (String, usize, Option<usize>, bool, usize);

#[derive(serde::Deserialize)]
struct Samples {
    answers: Vec<Recorded>,
    outcomes: Vec<Outcome>,
    cases: Vec<Case>,
}

#[derive(serde::Deserialize)]
struct Outcome {
    result: Value,
    /// Each request with its body.
    requests: Vec<(String, Value)>,
}

fn reply((status, kind, body): &Recorded, location: Option<&str>) -> Reply {
    if *status == 0 {
        return Reply::Drop;
    }
    let kind = kind.iter().map(|kind| ("Content-Type", kind.as_str()));
    let location = location.map(|to| ("Location", to));
    // A client that waits before it asks again waits no time here.
    let headers = [("Retry-After", "0")].into_iter().chain(kind);
    Reply::Full {
        status: *status,
        headers: headers
            .chain(location)
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
        body: body.clone().into_bytes(),
    }
}

/// What the page makes of the answer to a call.
fn made_of(call: &str, server: &str) -> Value {
    let task = match call {
        "options" => Task::Options,
        "password" => Task::Password(PasswordArguments {
            username: USERNAME.to_owned(),
            password: PASSWORD.to_owned(),
        }),
        _ => unreachable!("{call}"),
    };
    let call = Call {
        task,
        server: server.to_owned(),
        device: Arc::new(device()),
        ticket: 0,
    };
    let api = Api {
        server,
        headers: &[],
        stop: &Stop::default(),
    };
    let answer = call.make(api, &Memory::default());
    if matches!(call.task, Task::Options) {
        return json!(options_of(answer));
    }
    let options = SignInOptions {
        password_available: true,
        provider_name: Some("Example".to_owned()),
        directory_name: Some("Directory".to_owned()),
    };
    match login_of(answer, &options) {
        Ok(tokens) => json!({ "tokens": tokens }),
        Err(failure) => json!({ "error": failure.text, "turned_off": failure.turned_off }),
    }
}

/// The record leaves out what an answer doesn't say.
fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(members) => {
            let said = members.into_iter().filter(|(_, member)| !member.is_null());
            said.map(|(name, member)| (name, without_nulls(member)))
                .collect::<BTreeMap<_, _>>()
                .into_iter()
                .collect()
        }
        other => other,
    }
}

/// The page's word for an answer that can't be read. The first version left that to its page.
fn unreadable(call: &str) -> Value {
    match call {
        "options" => Value::Null,
        _ => json!({ "error": "Network error. Check your connection.", "turned_off": false }),
    }
}

fn line(request: &Sent) -> (String, Value) {
    let body = serde_json::from_slice(&request.body).unwrap_or_default();
    (format!("{} {}", request.method, request.target), body)
}

#[test]
fn every_answer_is_taken_as_recorded() {
    let samples = include_str!("../../../tests/data/sign-in-answers.json");
    let samples: Samples = serde_json::from_str(samples).unwrap();
    // Side by side: together they take many seconds.
    std::thread::scope(|scope| {
        for cases in samples.cases.chunks(samples.cases.len().div_ceil(8)) {
            scope.spawn(|| compare(cases, &samples));
        }
    });
}

fn compare(cases: &[Case], samples: &Samples) {
    for (call, first, end, elsewhere, outcome) in cases {
        let about = format!("{call} {:?} {end:?} {elsewhere}", samples.answers[*first]);
        let end = end.map(|end| samples.answers[end].clone());
        let there = end.clone();
        let other = TestServer::start(move |_| reply(there.as_ref().unwrap(), None));
        let location = end.as_ref().map(|_| match elsewhere {
            true => format!("{}/moved", other.base),
            false => "/moved?x=1".to_owned(),
        });
        let first = samples.answers[*first].clone();
        let server = TestServer::start(move |request| match &end {
            Some(end) if request.path() == "/moved" => reply(end, None),
            _ => reply(&first, location.as_deref()),
        });

        let result = without_nulls(made_of(call, &server.base));

        let outcome = &samples.outcomes[*outcome];
        let expected = match &outcome.result {
            recorded if recorded == "unreadable" => unreadable(call),
            recorded => recorded.clone(),
        };
        assert_eq!(result, expected, "{about}");
        let requests: Vec<_> = server.requests().iter().map(line).collect();
        assert_eq!(requests, outcome.requests, "{about}");
        // A name and a password stay with the server that was chosen, even if it says otherwise.
        assert!(other.requests().is_empty(), "{about}");
    }
}

/// Neither a busy server nor a connection that is lost after the request makes Bale send a password again, whether or not
/// the connection was used before.
#[test]
fn a_password_is_sent_once() {
    let statuses = [
        429, 502, 503, 504, 401, 301, 302, 303, 307, 308, /* lost */ 0,
    ];
    for used in [false, true] {
        for status in statuses {
            let server = TestServer::start(move |request| match request.method.as_str() {
                "POST" => reply(&(status, None, "{}".to_owned()), Some("/moved")),
                _ => reply(&(200, None, "{}".to_owned()), None),
            });
            if used {
                made_of("options", &server.base);
            }
            assert!(made_of("password", &server.base)["error"].is_string());
            let requests = server.requests();
            let sent: Vec<_> = requests
                .iter()
                .filter(|sent| sent.method == "POST")
                .collect();
            assert_eq!(sent.len(), 1, "{used} {status}");
            assert_eq!(requests.len(), 1 + usize::from(used), "{used} {status}");
            let body: Value = serde_json::from_slice(&sent[0].body).unwrap();
            assert_eq!(body, json!({ "username": USERNAME, "password": PASSWORD }));
        }
    }
}
