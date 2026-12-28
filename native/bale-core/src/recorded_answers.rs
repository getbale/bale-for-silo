//! What each call asks a server and makes of its answers: answers of every status and shape, those with odd fields above
//! all. They were recorded while the app's first version, whose client was generated from the server's openapi.json, gave
//! the same for them.
//!
//! A fixture has one value a line that comes more than once, an empty line, and then a case a line. «n» stands for the
//! value on line n, from 0. In a case `http://server` is the server, and `http://elsewhere` another one.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::api::{Api, ApiError, Stop};
use crate::catalog::Page;
use crate::player_session::tests::recorded_bodies::whole as with_shared_values;
use crate::session_memory::Memory;
use crate::sign_in::Headers;
use crate::test_http::{Reply, Request, TestServer};

mod account;
mod calendar;
mod films;
mod looks;
mod opened;
mod pages;
mod playback;
mod settings;
mod texts;
mod titles;

/// What a call comes to: its result as JSON, and the page it made.
type Outcome = Result<(Value, Option<Page>), ApiError>;

/// Runs the call of this name.
type Run = fn(&str, &Value, Api, &Memory) -> Outcome;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    call: String,
    #[serde(default)]
    with: Value,
    #[serde(default)]
    asked: Vec<Asked>,
    /// The server's address goes on after the host.
    #[serde(default)]
    prefix: String,
    /// The one before it was asked with the same memory.
    #[serde(default)]
    goes_on: bool,
    #[serde(default, deserialize_with = "even_null")]
    gives: Option<Value>,
    fails: Option<Value>,
    /// What the page answers then: the question, what it is about, and the answer.
    #[serde(default)]
    then: Vec<(String, Value, Value)>,
}

/// A request, and the server's answer to it.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    to: String,
    #[serde(default)]
    body: String,
    /// 0: the connection closes without an answer.
    #[serde(default = "ok")]
    status: u16,
    #[serde(rename = "type")]
    content_type: Option<String>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    headers: Vec<(String, String)>,
}

fn ok() -> u16 {
    200
}

/// A result of null is a result.
fn even_null<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(value).map(Some)
}

/// Each line of a fixture's cases with its shared values.
fn lines(fixture: &str) -> Vec<String> {
    let (values, cases) = fixture.split_once("\n\n").expect("values and cases");
    let mut shared = Vec::new();
    for value in values.lines() {
        shared.push(with_shared_values(value, &shared));
    }
    let whole = |case| with_shared_values(case, &shared);
    cases.lines().map(whole).collect()
}

/// From the text, as the app gets it: a number like NaN has its name there, which is borrowed.
fn read<T: DeserializeOwned>(value: &Value) -> T {
    serde_json::from_str(&value.to_string()).unwrap_or_else(|error| panic!("{error}: {value}"))
}

fn written(result: Result<impl serde::Serialize, ApiError>) -> Outcome {
    Ok((json!(result?), None))
}

/// The two servers, what they answer to the next requests and what is wrong with those they got.
struct Servers {
    server: TestServer,
    elsewhere: TestServer,
    script: Arc<Mutex<Script>>,
}

#[derive(Default)]
struct Script {
    expected: VecDeque<Asked>,
    /// The addresses of the two.
    addresses: Vec<(&'static str, String)>,
    wrong: Vec<String>,
}

const LOGIN: [(&str, &str); 3] = [
    ("Authorization", "Bearer s3cret"),
    ("X-Profile-Id", "viewer"),
    ("X-Profile-Token", "proof"),
];

impl Script {
    /// The answer to a request. Two that go out at once may come in any order.
    fn answer(&mut self, prefix: &str, request: &Request) -> Reply {
        let to = format!("{prefix}{} {}", request.method, request.target);
        let body = self.known(&String::from_utf8_lossy(&request.body));
        let mut expected = self.expected.iter();
        let Some(at) = expected.position(|asked| asked.to == to && asked.body == body) else {
            self.wrong.push(format!("asked {to} {body}"));
            return Reply::status(500);
        };
        if let Some(wrong) = wrong_login(request, prefix.is_empty()) {
            self.wrong.push(format!("{to}: {wrong}"));
        }
        let asked = self.expected.remove(at).expect("it is there");
        if asked.status == 0 {
            return Reply::Drop;
        }
        let mut headers = asked.headers;
        for (_, value) in &mut headers {
            *value = self.real(value);
        }
        let kind = asked.content_type.map(|kind| ("Content-Type".into(), kind));
        headers.extend(kind);
        Reply::Full {
            status: asked.status,
            headers,
            body: self.real(&asked.text).into_bytes(),
        }
    }

    fn real(&self, text: &str) -> String {
        let replace = |text: String, (name, address): &(&str, String)| text.replace(name, address);
        self.addresses.iter().fold(text.to_owned(), replace)
    }

    fn known(&self, text: &str) -> String {
        let replace = |text: String, (name, address): &(&str, String)| text.replace(address, name);
        self.addresses.iter().fold(text.to_owned(), replace)
    }
}

/// The server gets the login and the profile with every request, and nobody else gets either.
fn wrong_login(request: &Request, is_own: bool) -> Option<String> {
    let sent = |name: &str| {
        let mut headers = request.headers.iter();
        let header = headers.find(|(key, _)| key.eq_ignore_ascii_case(name));
        header.map(|(_, value)| value.as_str())
    };
    let is_right = |&(name, value): &(&str, &str)| sent(name) == is_own.then_some(value);
    let (name, _) = LOGIN.iter().find(|header| !is_right(header))?;
    Some(format!("{name} is {:?}", sent(name)))
}

impl Servers {
    fn start() -> Self {
        let script = Arc::new(Mutex::new(Script::default()));
        let serve = |prefix: &'static str| {
            let script = Arc::clone(&script);
            TestServer::start(move |request| script.lock().unwrap().answer(prefix, request))
        };
        let (server, elsewhere) = (serve(""), serve("elsewhere "));
        script.lock().unwrap().addresses = vec![
            ("http://server", server.base.clone()),
            ("http://elsewhere", elsewhere.base.clone()),
        ];
        Self {
            server,
            elsewhere,
            script,
        }
    }

    /// What is wrong with how a call went, if anything.
    fn play(&self, case: &Case, memory: &Memory, run: Run) -> Result<(), String> {
        self.script.lock().unwrap().expected = case.asked.clone().into();
        let headers: Headers = LOGIN
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into();
        let server = format!("{}{}", self.server.base, case.prefix);
        let api = Api {
            server: &server,
            headers: &headers,
            stop: &Stop::default(),
        };
        let with = self.real(&case.with);
        let outcome = run(&case.call, &with, api, memory);
        let (wrong, left) = {
            let mut script = self.script.lock().unwrap();
            let left = std::mem::take(&mut script.expected);
            (std::mem::take(&mut script.wrong), left)
        };
        if let Some(wrong) = wrong.first() {
            return Err(wrong.clone());
        }
        if let Some(asked) = left.front() {
            return Err(format!("did not ask {} {}", asked.to, asked.body));
        }
        let mut page = match (outcome, &case.gives, &case.fails) {
            (Ok((result, page)), Some(expected), None) => {
                self.compare("gives", &result, expected)?;
                page
            }
            (Err(error), None, Some(expected)) => {
                self.compare("fails with", &failure(&error), expected)?;
                None
            }
            (Ok(_), ..) => return Err("did not fail".into()),
            (Err(error), ..) => return Err(format!("failed: {error:?}")),
        };
        for (name, about, expected) in &case.then {
            let asked = page.as_ref().ok_or("made no page")?;
            let about = self.real(about).to_string();
            if let Some(edit) = name.strip_prefix("edit ") {
                page = Some(asked.edit(edit, about.as_bytes())?);
                continue;
            }
            let answer = asked.call(name, about.as_bytes())?;
            let answer = serde_json::from_slice(&answer).map_err(|error| error.to_string())?;
            self.compare(&format!("{name} of {about}"), &answer, expected)?;
        }
        Ok(())
    }

    fn real(&self, value: &Value) -> Value {
        let text = self.script.lock().unwrap().real(&value.to_string());
        serde_json::from_str(&text).expect("JSON")
    }

    fn compare(&self, what: &str, actual: &Value, expected: &Value) -> Result<(), String> {
        let text = self.script.lock().unwrap().known(&actual.to_string());
        let actual = serde_json::from_str::<Value>(&text).expect("JSON");
        match difference(&actual, expected, String::new()) {
            None => Ok(()),
            Some(difference) => Err(format!("{what}: {difference}")),
        }
    }
}

/// The first place where two values differ. A whole number may be written with a point or without.
fn difference(actual: &Value, expected: &Value, at: String) -> Option<String> {
    match (actual, expected) {
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
            a.iter().find_map(|(key, a)| {
                let at = format!("{at}.{key}");
                match b.get(key) {
                    Some(b) => difference(a, b, at),
                    None => Some(format!("{at} is new")),
                }
            })
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            let mut both = a.iter().zip(b).enumerate();
            both.find_map(|(index, (a, b))| difference(a, b, format!("{at}[{index}]")))
        }
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => None,
        _ if actual == expected => None,
        _ => Some(format!("{at} is {actual}, not {expected}")),
    }
}

/// A failure as it was recorded.
fn failure(error: &ApiError) -> Value {
    let refusal = match error {
        ApiError::Stopped => return json!({ "error": "stopped" }),
        ApiError::NoAnswer(failure) => {
            return json!({ "error": "no_answer", "failure": *failure as u32 });
        }
        ApiError::Unreadable => return json!({ "error": "unreadable" }),
        ApiError::Invalid(message) => return json!({ "error": "invalid", "message": message }),
        ApiError::OtherQuery => return json!({ "error": "other_query" }),
        ApiError::Refused(refusal) => refusal,
    };
    let mut failure = json!(refusal);
    failure["error"] = json!("refused");
    failure
}

/// Replays a fixture's cases on a server of the test's own.
fn replay(fixture: &str, at_least: usize, run: Run) {
    let servers = Servers::start();
    let mut memory = Memory::default();
    let (mut wrong, mut compared) = (Vec::new(), 0);
    for (at, line) in lines(fixture).iter().enumerate() {
        let case: Case =
            serde_json::from_str(line).unwrap_or_else(|error| panic!("{error}: {line}"));
        if !case.goes_on {
            memory = Memory::default();
        }
        if let Err(difference) = servers.play(&case, &memory, run) {
            wrong.push(format!("case {at}, {}: {difference}", case.call));
        }
        compared += 1;
    }
    let first = wrong[..wrong.len().min(12)].join("\n");
    let count = wrong.len();
    assert!(wrong.is_empty(), "{count} of {compared} differ\n{first}");
    assert!(compared >= at_least, "{compared}");
    let elsewhere = servers.elsewhere.requests();
    assert!(elsewhere.iter().all(|request| request.body.is_empty()));
}
