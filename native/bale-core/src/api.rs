//! Requests to the Silo API whose answers stay in Rust (docs/rust-port.md, "Page data"). The caller hands over the headers
//! that carry the login; a 401 ends the call, and the caller renews the login and starts it again. On the way a request
//! gets retries of a busy server (`http::retry_delay`), and redirects that keep the headers on the same server only
//! (http_redirect.rs). [`Rules`] are how much of that it gets.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;

use crate::http_redirect::{MAX_REDIRECTS, is_same_server, resolve};
use crate::http_request::{self, Failure, Request, Response};

pub mod answer;
mod rules;
pub use rules::{Repeat, Rules};

/// The caller's wish to end a call. It ends a wait at once and a request at its next bytes.
#[derive(Default)]
pub struct Stop {
    stopped: AtomicBool,
    lock: Mutex<()>,
    changed: Condvar,
}

impl Stop {
    pub fn stop(&self) {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        self.stopped.store(true, Ordering::Release);
        self.changed.notify_all();
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// For a request that [`Api`] doesn't send itself.
    pub fn flag(&self) -> &AtomicBool {
        &self.stopped
    }

    /// Asks `is_over` again after every [`Stop::wake`], until it says so, the stop comes or it is `until`.
    pub(crate) fn wait_for(&self, until: Option<Instant>, mut is_over: impl FnMut() -> bool) {
        let mut guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        while !is_over() && !self.is_stopped() {
            let left = until.map(|until| until.saturating_duration_since(Instant::now()));
            guard = match left {
                None => (self.changed.wait(guard)).unwrap_or_else(PoisonError::into_inner),
                Some(Duration::ZERO) => return,
                Some(left) => {
                    let waited = self.changed.wait_timeout(guard, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
    }

    pub(crate) fn wake(&self) {
        let _guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        self.changed.notify_all();
    }

    /// Waits for `delay`. False once stopped.
    pub fn wait(&self, delay: Duration) -> bool {
        let guard = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let _guard = self
            .changed
            .wait_timeout_while(guard, delay, |()| !self.is_stopped())
            .unwrap_or_else(PoisonError::into_inner);
        !self.is_stopped()
    }
}

/// Why a call has no result.
#[derive(Clone, Debug)]
pub enum ApiError {
    /// The caller ended it.
    Stopped,
    /// No whole answer arrived.
    NoAnswer(Failure),
    /// The server's answer is not 2xx.
    Refused(Refusal),
    /// The server's answer is 2xx, but not the JSON it should be.
    Unreadable,
    /// The answer is JSON, but says what it must not say.
    Invalid(&'static str),
    /// The caller asked to go on from a page of another query.
    OtherQuery,
}

impl From<Failure> for ApiError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Cancelled => ApiError::Stopped,
            failure => ApiError::NoAnswer(failure),
        }
    }
}

impl ApiError {
    /// A refused login ends the whole call, whatever the request was for: the caller renews it and starts again.
    pub fn is_login_rejected(&self) -> bool {
        matches!(self, ApiError::Refused(refusal) if refusal.login_rejected)
    }

    /// The same call may succeed later: there was no answer, or that of a server that is busy or has a fault
    /// (HomeSectionHydrator.kt isTransientHomeReadFailure). What was refused stays refused.
    pub fn can_pass(&self) -> bool {
        match self {
            ApiError::NoAnswer(_) => true,
            ApiError::Refused(refusal) => matches!(refusal.status, 408 | 429 | 500..=599),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Refusal {
    pub status: u16,
    /// The server itself said 401. Another host's 401, after a redirect, says nothing about this login.
    pub login_rejected: bool,
    /// It should have been a problem document, but can't be read, or a renewal's refusal isn't the server's own. Only the
    /// account's and the player's calls say so (api/answer.rs and account_calls/session.rs).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unreadable: bool,
    #[serde(flatten)]
    pub problem: Problem,
    /// The parts of the request that the server found wrong. Only the player's calls say so (playback_calls.rs).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<RequestError>,
}

/// Where a request is wrong, and how. The server also repeats the value it was sent, which stays out of here.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct RequestError {
    pub location: Option<String>,
    pub code: Option<String>,
}

/// The parts of a problem document (RFC 9457) that Bale shows or acts on.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub title: Option<String>,
    pub detail: Option<String>,
    /// Which of several causes it was, for the few problems that say so (`playback_session_ended`). Boxed to keep every
    /// call's error small.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Box<str>>,
}

impl Problem {
    /// An answer that is no problem document, such as a proxy's page, says nothing.
    fn read(body: &[u8]) -> Problem {
        Problem::of(&serde_json::from_slice(body).unwrap_or_default())
    }

    pub fn of(document: &serde_json::Value) -> Problem {
        let text = |name| document.get(name)?.as_str().map(str::to_owned);
        Problem {
            kind: text("type"),
            title: text("title"),
            detail: text("detail"),
            reason: text("reason").map(String::into_boxed_str),
        }
    }
}

/// The last answer to a request, whatever its status.
pub struct Answer {
    pub response: Response,
    /// The server's own, not that of a host it sent the request to.
    pub same_server: bool,
    /// The server was still busy after every repeat that the rules allow.
    pub stayed_busy: bool,
}

impl Answer {
    fn is_login_rejected(&self) -> bool {
        self.response.status == 401 && self.same_server
    }

    pub fn refusal(&self) -> Refusal {
        Refusal {
            status: self.response.status,
            login_rejected: self.is_login_rejected(),
            unreadable: false,
            problem: Problem::read(&self.response.body),
            errors: Vec::new(),
        }
    }
}

/// A Silo server as one call may use it.
#[derive(Clone, Copy)]
pub struct Api<'a> {
    /// The server's address without a slash at its end.
    pub server: &'a str,
    /// The login, the profile and the client's names. Credentials: never log them.
    pub headers: &'a [(String, String)],
    pub stop: &'a Stop,
}

impl Api<'_> {
    /// Reads `path` (which starts with a slash; variable parts through [`encoded`]). An empty answer reads as `null`.
    pub fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let body = self.get_bytes(path, query)?;
        let body = if body.is_empty() { b"null" } else { &body[..] };
        serde_json::from_slice(body).map_err(|_| ApiError::Unreadable)
    }

    pub fn get_bytes(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, ApiError> {
        self.ask(&Rules::USUAL, "GET", path, query, b"")
    }

    /// Reads the answer to a question that is JSON. It must be safe to send twice: a busy server gets it again.
    pub fn post_bytes(
        &self,
        path: &str,
        query: &[(&str, &str)],
        body: &[u8],
    ) -> Result<Vec<u8>, ApiError> {
        self.ask(&Rules::USUAL, "POST", path, query, body)
    }

    /// Asks for something each request makes anew. It is sent once: a busy server's words are an answer like any other, and
    /// only a refused login ends the call.
    pub fn post_once(&self, path: &str) -> Result<Response, ApiError> {
        let answer = self.answer(&Rules::ONCE, "POST", path, &[], b"")?;
        if answer.is_login_rejected() {
            return Err(ApiError::Refused(answer.refusal()));
        }
        Ok(answer.response)
    }

    /// Writes `body`, which is JSON, or just that `path` is so.
    pub fn put(&self, path: &str, body: &[u8]) -> Result<(), ApiError> {
        self.put_bytes(path, body).map(drop)
    }

    /// [`put`](Self::put), with the server's answer.
    pub fn put_bytes(&self, path: &str, body: &[u8]) -> Result<Vec<u8>, ApiError> {
        self.ask(&Rules::USUAL, "PUT", path, &[], body)
    }

    pub fn delete(&self, path: &str) -> Result<(), ApiError> {
        self.ask(&Rules::USUAL, "DELETE", path, &[], b"").map(drop)
    }

    /// The body of a 2xx answer.
    pub fn ask(
        &self,
        rules: &Rules,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: &[u8],
    ) -> Result<Vec<u8>, ApiError> {
        let answer = self.answer(rules, method, path, query, body)?;
        if (200..300).contains(&answer.response.status) {
            return Ok(answer.response.body);
        }
        Err(ApiError::Refused(answer.refusal()))
    }

    /// Sends a request by `rules`. An empty `body` is none.
    pub fn answer(
        &self,
        rules: &Rules,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: &[u8],
    ) -> Result<Answer, ApiError> {
        let mut url = format!("{}{path}", self.server);
        for (index, (name, value)) in query.iter().enumerate() {
            url.push(if index == 0 { '?' } else { '&' });
            url.push_str(name);
            url.push('=');
            url.push_str(&encoded(value));
        }
        let deadline = Instant::now() + rules.limit;
        let mut attempt = 0;
        loop {
            let mut answer = self.follow(rules, method, &url, body, attempt, deadline)?;
            if rules.repeat != Repeat::WhenLostOrBusy {
                return Ok(answer);
            }
            attempt += 1;
            let (status, after) = (
                answer.response.status,
                answer.response.header("retry-after"),
            );
            let delay = crate::http::retry_delay(status, after, attempt, crate::http::unix_now());
            // After the last retry, or before a wait that is longer than the request may take, the server's own words
            // are the result.
            match delay.filter(|delay| Instant::now() + *delay < deadline) {
                Some(delay) if self.stop.wait(delay) => {}
                Some(_) => return Err(ApiError::Stopped),
                None => {
                    answer.stayed_busy = crate::http::is_busy(status);
                    return Ok(answer);
                }
            }
        }
    }

    /// The answer at the end of the redirects.
    fn follow(
        &self,
        rules: &Rules,
        mut method: &str,
        url: &str,
        mut body: &[u8],
        attempt: u32,
        deadline: Instant,
    ) -> Result<Answer, ApiError> {
        let mut url = url.to_owned();
        let mut same_server = true;
        for _ in 0..=MAX_REDIRECTS {
            if self.stop.is_stopped() {
                return Err(ApiError::Stopped);
            }
            let mut headers: Vec<_> = self.headers.to_vec();
            if !same_server {
                // Nothing about the user or the console leaves the server, not even back to it from elsewhere.
                headers.retain(|(name, _)| name.eq_ignore_ascii_case("cache-control"));
            }
            headers.push(("Accept".into(), "application/json".into()));
            if !body.is_empty() {
                headers.push(("Content-Type".into(), "application/json".into()));
            }
            if attempt > 0 {
                headers.push(("Retry-Attempt".into(), attempt.to_string()));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            let request = Request {
                method: method.into(),
                url: url.clone(),
                headers,
                timeout_ms: left.as_millis() as u64,
                max_body: rules.max_answer,
                truncate: rules.cut,
                speed_test: None,
                once: rules.repeat == Repeat::Never,
            };
            let response = http_request::execute(request, body, self.stop.flag())?;
            let moved = rules.redirects && matches!(response.status, 301 | 302 | 303 | 307 | 308);
            let target = moved
                .then(|| response.header("location"))
                .flatten()
                .and_then(|location| resolve(&url, location));
            let Some(target) = target else {
                return Ok(Answer {
                    response,
                    same_server,
                    stayed_busy: false,
                });
            };
            if url.starts_with("https:") && !target.starts_with("https:") {
                return Err(ApiError::NoAnswer(Failure::Other));
            }
            // "See other" is always read, and only a POST that moved becomes a read too.
            if response.status == 303 || matches!(response.status, 301 | 302) && method == "POST" {
                (method, body) = ("GET", b"");
            }
            same_server &= is_same_server(&url, &target);
            if !same_server && !body.is_empty() {
                return Err(ApiError::NoAnswer(Failure::Other));
            }
            url = target;
        }
        Err(ApiError::NoAnswer(Failure::Other))
    }
}

/// A value as part of a path or query: everything but RFC 3986's unreserved characters percent-encoded.
pub fn encoded(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            text.push(char::from(byte));
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{self, Reply, TestServer};
    use serde_json::{Value, json};

    fn login() -> Vec<(String, String)> {
        [
            ("Authorization", "Bearer a"),
            ("X-Profile-Id", "p"),
            ("X-Profile-Token", "proof"),
            ("X-Silo-Device-Id", "device"),
            ("X-Silo-Client", "Bale"),
            ("X-Of-Another-Day", "private too"),
            ("User-Agent", "Bale test"),
            ("Cache-Control", "no-store"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .to_vec()
    }

    fn get(server: &TestServer, path: &str, query: &[(&str, &str)]) -> Result<Value, ApiError> {
        Api {
            server: &server.base,
            headers: &login(),
            stop: &Stop::default(),
        }
        .get(path, query)
    }

    fn reply(status: u16, headers: &[(&str, &str)], body: Value) -> Reply {
        Reply::Full {
            status,
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            body: body.to_string().into_bytes(),
        }
    }

    fn sent<'a>(request: &'a test_http::Request, name: &str) -> Option<&'a str> {
        let mut headers = request.headers.iter();
        headers
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn a_request_carries_the_login_and_encodes_its_values() {
        let server = TestServer::start(|_| reply(200, &[], json!({ "ok": 1 })));
        let path = format!("/api/v2/library/{}/sections", encoded("a/b c"));
        let answer = get(&server, &path, &[("q", "é&=+"), ("limit", "50")]).unwrap();
        assert_eq!(answer, json!({ "ok": 1 }));
        let request = &server.requests()[0];
        assert_eq!(
            request.target,
            "/api/v2/library/a%2Fb%20c/sections?q=%C3%A9%26%3D%2B&limit=50"
        );
        assert_eq!(sent(request, "authorization"), Some("Bearer a"));
        assert_eq!(sent(request, "accept"), Some("application/json"));
        assert_eq!(sent(request, "user-agent"), Some("Bale test"));
        assert_eq!(sent(request, "retry-attempt"), None);
    }

    #[test]
    fn an_empty_answer_is_null_and_other_text_is_unreadable() {
        let server = TestServer::start(|request| match request.path() {
            "/empty" => Reply::status(204),
            _ => Reply::ok(b"<html>".to_vec()),
        });
        assert_eq!(get(&server, "/empty", &[]).unwrap(), Value::Null);
        assert!(matches!(
            get(&server, "/page", &[]),
            Err(ApiError::Unreadable)
        ));
    }

    #[test]
    fn a_refusal_keeps_the_servers_words() {
        let server = TestServer::start(|request| match request.path() {
            "/gone" => reply(
                404,
                &[],
                json!({ "type": "x/not_found", "title": "Not found", "detail": "No such title", "status": 404 }),
            ),
            "/login" => reply(401, &[], json!({ "title": 7 })),
            _ => Reply::Full {
                status: 500,
                headers: Vec::new(),
                body: b"<html>".to_vec(),
            },
        });
        let refusal = |path| match get(&server, path, &[]) {
            Err(error @ ApiError::Refused(_)) => {
                let rejected = error.is_login_rejected();
                let ApiError::Refused(refusal) = error else {
                    unreachable!()
                };
                assert_eq!(rejected, refusal.login_rejected);
                refusal
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(
            serde_json::to_value(refusal("/gone")).unwrap(),
            json!({ "status": 404, "login_rejected": false,
                "type": "x/not_found", "title": "Not found", "detail": "No such title" })
        );
        assert!(refusal("/login").login_rejected);
        assert_eq!(refusal("/login").problem, Problem::default());
        let broken = refusal("/broken");
        assert_eq!((broken.status, broken.login_rejected), (500, false));
        assert_eq!(broken.problem, Problem::default());
        // None of these is asked for again.
        assert_eq!(server.requests().len(), 4);
    }

    #[test]
    fn a_busy_server_is_asked_again_and_has_the_last_word() {
        let server = TestServer::start(|request| {
            let attempt = sent(request, "retry-attempt").unwrap_or("0");
            match (request.path(), attempt) {
                ("/later", "1") => reply(200, &[], json!(attempt)),
                ("/long", _) => reply(503, &[("Retry-After", "120")], json!({ "title": "Down" })),
                _ => reply(503, &[("Retry-After", "0")], json!({ "title": "Busy" })),
            }
        });
        assert_eq!(get(&server, "/later", &[]).unwrap(), json!("1"));
        assert_eq!(server.requests().len(), 2);
        for (path, title, requests) in [("/busy", "Busy", 4), ("/long", "Down", 1)] {
            let before = server.requests().len();
            let Err(ApiError::Refused(refusal)) = get(&server, path, &[]) else {
                panic!("{path}")
            };
            assert_eq!(refusal.status, 503);
            assert_eq!(refusal.problem.title.as_deref(), Some(title));
            assert_eq!(server.requests().len() - before, requests, "{path}");
        }
    }

    /// The names of a request's headers, sorted.
    fn names(request: &test_http::Request) -> Vec<String> {
        let names = request.headers.iter().map(|(name, _)| name);
        let mut names: Vec<_> = names.map(|name| name.to_ascii_lowercase()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_redirect_that_leaves_the_server_takes_no_login_along() {
        let other = TestServer::start(|_| reply(401, &[], json!({})));
        let target = format!("{}/away?token=t", other.base);
        let server = TestServer::start(move |request| match &request.path()[1..] {
            "loop" => reply(302, &[("Location", "/loop")], json!({})),
            status => reply(status.parse().unwrap(), &[("Location", &target)], json!({})),
        });
        for status in [301, 302, 303, 307, 308] {
            let error = get(&server, &format!("/{status}"), &[]).unwrap_err();
            // Another server's 401 is a refusal, but not of this login.
            assert!(matches!(&error, ApiError::Refused(refusal) if refusal.status == 401));
            assert!(!error.is_login_rejected());
            let asked = server.requests();
            assert!(names(asked.last().unwrap()).contains(&"x-of-another-day".to_owned()));
            let away = other.requests();
            let away = away.last().unwrap();
            assert_eq!((&*away.method, &*away.target), ("GET", "/away?token=t"));
            let public = [
                "accept",
                "accept-encoding",
                "cache-control",
                "host",
                "user-agent",
            ];
            assert_eq!(names(away), public, "{status}");
            assert_eq!(sent(away, "user-agent"), Some("Bale"));
            assert_eq!(sent(away, "cache-control"), Some("no-store"));
        }
        assert_eq!(other.requests().len(), 5);
        assert!(matches!(
            get(&server, "/loop", &[]),
            Err(ApiError::NoAnswer(Failure::Other))
        ));
    }

    #[test]
    fn a_redirect_on_the_same_server_keeps_the_login() {
        let server = TestServer::start(move |request| match request.path() {
            "/moved" => reply(307, &[("Location", "/here")], json!({})),
            "/expired" => reply(302, &[("Location", "/login")], json!({})),
            "/login" => reply(401, &[], json!({})),
            _ => reply(200, &[], json!("here")),
        });
        assert_eq!(get(&server, "/moved", &[]).unwrap(), json!("here"));
        // The caller renews the login and asks for the first address again.
        let refused = get(&server, "/expired", &[]).unwrap_err();
        assert!(refused.is_login_rejected());
        for moved in server.requests().chunks(2) {
            assert_eq!(sent(&moved[1], "authorization"), Some("Bearer a"));
            assert_eq!(names(&moved[0]), names(&moved[1]));
        }
    }

    #[test]
    fn a_question_is_sent_again_but_never_to_another_server() {
        let other = TestServer::start(|_| reply(200, &[], json!({})));
        let target = format!("{}/away", other.base);
        let server = TestServer::start(move |request| {
            let retried = sent(request, "retry-attempt").is_some();
            match request.path() {
                "/busy" if !retried => reply(503, &[("Retry-After", "0")], json!({})),
                "/kept" => reply(307, &[("Location", "/here")], json!({})),
                "/seen" => reply(302, &[("Location", "/here")], json!({})),
                "/left/307" => reply(307, &[("Location", &target)], json!({})),
                "/left/308" => reply(308, &[("Location", &target)], json!({})),
                _ => reply(200, &[], json!(1)),
            }
        });
        let stop = Stop::default();
        let api = Api {
            server: &server.base,
            headers: &login(),
            stop: &stop,
        };
        let post = |path: &str| api.post_bytes(path, &[("w", "1")], b"{}");
        for (path, method, body) in [
            ("/busy", "POST", "{}"),
            ("/kept", "POST", "{}"),
            ("/seen", "GET", ""),
        ] {
            assert_eq!(post(path).unwrap(), b"1", "{path}");
            let requests = server.requests();
            let [.., first, last] = &requests[..] else {
                panic!("{path}")
            };
            assert_eq!((&*first.method, &*first.body), ("POST", &b"{}"[..]));
            assert_eq!(sent(first, "content-type"), Some("application/json"));
            assert_eq!(first.target, format!("{path}?w=1"));
            assert_eq!((&*last.method, &*last.body), (method, body.as_bytes()));
        }
        for path in ["/left/307", "/left/308"] {
            let kept = post(path);
            assert!(matches!(kept, Err(ApiError::NoAnswer(Failure::Other))));
        }
        assert!(other.requests().is_empty());
    }

    #[test]
    fn a_write_keeps_its_method_and_says_only_what_it_has() {
        let server = TestServer::start(|request| {
            let retried = sent(request, "retry-attempt").is_some();
            match request.path() {
                "/busy" if !retried => reply(503, &[("Retry-After", "0")], json!({})),
                "/moved" => reply(302, &[("Location", "/here")], json!({})),
                "/seen" => reply(303, &[("Location", "/here")], json!({})),
                "/gone" => reply(404, &[], json!({ "title": "Not found" })),
                _ => Reply::status(204),
            }
        });
        let stop = Stop::default();
        let api = Api {
            server: &server.base,
            headers: &login(),
            stop: &stop,
        };
        for body in ["", r#"{"a":1}"#] {
            for (path, last) in [
                ("/set", ("PUT", body)),
                ("/busy", ("PUT", body)),
                ("/moved", ("PUT", body)),
                ("/seen", ("GET", "")),
            ] {
                api.put(path, body.as_bytes()).unwrap();
                let requests = server.requests();
                let request = requests.last().unwrap();
                assert_eq!(
                    (&*request.method, &*request.body),
                    (last.0, last.1.as_bytes()),
                    "{path}"
                );
                let has_type = sent(request, "content-type").is_some();
                assert_eq!(has_type, !last.1.is_empty(), "{path}");
            }
        }
        for path in ["/set", "/moved"] {
            api.delete(path).unwrap();
            let requests = server.requests();
            let request = requests.last().unwrap();
            assert_eq!((&*request.method, &*request.body), ("DELETE", &b""[..]));
        }
        let refused = api.delete("/gone");
        assert!(matches!(refused, Err(ApiError::Refused(refusal)) if refusal.status == 404));
    }

    #[test]
    fn stopping_ends_a_wait_at_once() {
        let server = TestServer::start(|_| reply(503, &[("Retry-After", "30")], json!({})));
        let stop = Stop::default();
        let start = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                stop.stop();
            });
            let api = Api {
                server: &server.base,
                headers: &[],
                stop: &stop,
            };
            assert!(matches!(
                api.get::<Value>("/busy", &[]),
                Err(ApiError::Stopped)
            ));
            assert!(matches!(
                api.get::<Value>("/busy", &[]),
                Err(ApiError::Stopped)
            ));
        });
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(server.requests().len(), 1);
    }
}
