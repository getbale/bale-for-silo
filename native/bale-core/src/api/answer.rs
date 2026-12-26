//! An answer as the generated client (Kiota) takes it. The account's calls keep to that exactly, because it decides who is
//! signed out: `SiloClient` ends the session when its renewal is refused with 400, 401 or 403, but not when a proxy
//! answers with a page of its own (`session::refresh` is stricter there than the generated client was). So do the player's:
//! a refusal's type decides whether a play is over (`PlaybackServerEnds`).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::api::{Answer, ApiError, Problem, Refusal};
use crate::catalog::wire::readable;
use crate::http_request::Response;

/// JSON from the server, read as an object. It may hold a login: no `Debug`.
#[derive(Default)]
pub struct Document(Value);

impl Document {
    /// None when the field is missing, null or of another type.
    pub fn get<T: Field>(&self, name: &str) -> Option<T> {
        field(&self.0, name)
    }

    /// Which of `names` a text says. As the generated client reads names: without case or surrounding space.
    pub fn one_of(&self, name: &str, names: &[&'static str]) -> Option<&'static str> {
        let text: String = self.get(name)?;
        let mut names = names.iter().copied();
        names.find(|name| text.trim().eq_ignore_ascii_case(name))
    }

    /// An object in this one. Something else than an object, but not null, is one without fields.
    pub fn object(&self, name: &str) -> Option<Document> {
        self.get(name)
    }

    /// The entries of a list of objects. One that is no object is an entry without fields.
    pub fn list(&self, name: &str) -> Vec<Document> {
        self.get(name).unwrap_or_default()
    }

    /// The entries of a list of texts, None for one that is no text. Anything but a list is an empty one.
    pub fn texts(&self, name: &str) -> Option<Vec<Option<String>>> {
        self.get(name)
    }

    /// The whole document as another type.
    pub fn read_as<T: Field>(&self) -> Option<T> {
        T::of(&self.0)
    }
}

/// What a field of an answer can hold.
pub trait Field: Sized {
    /// None when `value` is of another type. It is null only as an entry of a list.
    fn of(value: &Value) -> Option<Self>;
}

/// A field of `object`. None when it is missing, null or of another type.
pub fn field<T: Field>(object: &Value, name: &str) -> Option<T> {
    T::of(object.get(name).filter(|value| !value.is_null())?)
}

macro_rules! plain_fields {
    ($($kind:ty),*) => {$(
        impl Field for $kind {
            fn of(value: &Value) -> Option<Self> {
                Self::deserialize(value).ok()
            }
        }
    )*};
}
plain_fields!(String, bool, i64, f64);

/// Anything but an object is one without fields.
impl Field for Document {
    fn of(value: &Value) -> Option<Self> {
        Some(Self(value.clone()))
    }
}

/// An entry of a list that keeps those it can't read.
impl<T: Field> Field for Option<T> {
    fn of(value: &Value) -> Option<Self> {
        Some(T::of(value))
    }
}

/// Anything but a list is an empty one.
impl<T: Field> Field for Vec<T> {
    fn of(value: &Value) -> Option<Self> {
        let entries = value.as_array().into_iter().flatten();
        Some(entries.filter_map(T::of).collect())
    }
}

/// An object whose names the server chooses. A value that is no text is left out.
impl Field for BTreeMap<String, String> {
    fn of(value: &Value) -> Option<Self> {
        let entries = value.as_object().into_iter().flatten();
        let texts = entries.filter_map(|(name, value)| Some((name.clone(), String::of(value)?)));
        Some(texts.collect())
    }
}

/// Every failure: for a request whose failures are all read as problem documents, whatever openapi.json lists.
pub const EVERY_FAILURE: [u16; 200] = {
    let mut statuses = [400; 200];
    let mut index = 0;
    while index < statuses.len() {
        statuses[index] += index as u16;
        index += 1;
    }
    statuses
};

/// The JSON of an answer that is no failure, or None when it has none.
///
/// `problems` are the failures of this request that openapi.json has a problem document for. Only those are read, and one
/// that can't be is an unreadable refusal.
pub fn read(answer: &Answer, problems: &[u16]) -> Result<Option<Document>, ApiError> {
    accept(answer, problems)?;
    document(&answer.response)
}

/// Whether an answer is a failure, without a look at what a good one says.
pub fn accept(answer: &Answer, problems: &[u16]) -> Result<(), ApiError> {
    let status = answer.response.status;
    if matches!(status, 200..=299 | 301 | 302 | 304) {
        return Ok(());
    }
    let mut refusal = Refusal {
        status,
        login_rejected: status == 401 && answer.same_server,
        unreadable: false,
        problem: Problem::default(),
        errors: Vec::new(),
    };
    if problems.contains(&status) {
        match document(&answer.response) {
            Ok(document) => refusal.problem = Problem::of(&document.unwrap_or_default().0),
            // The generated client gave up on a server that stayed busy without a look at what it said.
            Err(_) => refusal.unreadable = !answer.stayed_busy,
        }
    }
    Err(ApiError::Refused(refusal))
}

/// The JSON of an answer, whatever its status, or None when it has none.
pub fn document(response: &Response) -> Result<Option<Document>, ApiError> {
    let has_body = !response.body.is_empty() && !matches!(response.status, 204 | 304);
    let Some(media_type) = response.media_type().filter(|_| has_body) else {
        return Ok(None);
    };
    let media_type = media_type.to_ascii_lowercase();
    let is_json = match media_type.strip_prefix("application/") {
        // Such as `application/problem+json`.
        Some(kind) => kind == "json" || kind.ends_with("+json"),
        None => false,
    };
    if !is_json {
        return Err(ApiError::Unreadable);
    }
    let body = response.body.strip_prefix(b"\xEF\xBB\xBF");
    let body = readable(body.unwrap_or(&response.body));
    // serde_json's own message quotes the answer.
    let value = serde_json::from_slice(&body).map_err(|_| ApiError::Unreadable)?;
    Ok(Some(Document(value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROBLEM: &str =
        r#"{ "type": "x/gone", "title": "Gone", "detail": "No", "status": 7, "reason": "admin" }"#;

    fn answer(status: u16, content_type: &str, body: &[u8]) -> Answer {
        let mut headers = vec![("content-length".into(), body.len().to_string())];
        if !content_type.is_empty() {
            headers.push(("content-type".into(), content_type.into()));
        }
        Answer {
            response: Response {
                status,
                headers,
                body: body.to_vec(),
                truncated: false,
            },
            same_server: true,
            stayed_busy: false,
        }
    }

    fn refusal(answer: &Answer) -> Refusal {
        match read(answer, &[400, 401]) {
            Err(ApiError::Refused(refusal)) => refusal,
            Err(_) => panic!("another error"),
            Ok(_) => panic!("no failure"),
        }
    }

    #[test]
    fn a_good_answer_is_json_or_nothing() {
        for status in [200, 201, 299, 301, 302] {
            for content_type in [
                "application/json",
                "Application/JSON; charset=utf-8",
                "application/vnd.x+json",
            ] {
                for body in ["{\"a\":1}", "\u{feff}{\"a\":1}"] {
                    let answer = answer(status, content_type, body.as_bytes());
                    let document = read(&answer, &[]).ok().flatten().unwrap();
                    assert_eq!(document.get("a"), Some(1), "{status} {content_type}");
                }
            }
            for (content_type, body) in [("", "{}"), (" ;", "{}"), ("application/json", "")] {
                let answer = answer(status, content_type, body.as_bytes());
                assert!(matches!(read(&answer, &[]), Ok(None)), "{content_type}");
            }
            for (content_type, body) in [
                ("text/html", "{}"),
                ("text/json", "{}"),
                ("application/jsonp", "{}"),
                ("application/json", "<html>"),
                ("application/json", " "),
            ] {
                let answer = answer(status, content_type, body.as_bytes());
                assert!(matches!(read(&answer, &[]), Err(ApiError::Unreadable)));
                assert!(accept(&answer, &[]).is_ok());
            }
        }
        for status in [204, 304] {
            let answer = answer(status, "text/html", b"<html>");
            assert!(matches!(read(&answer, &[]), Ok(None)));
        }
    }

    #[test]
    fn only_a_described_refusal_is_read() {
        for status in [400, 401] {
            for content_type in ["application/json", "application/problem+json"] {
                let refusal = refusal(&answer(status, content_type, PROBLEM.as_bytes()));
                assert_eq!((refusal.status, refusal.unreadable), (status, false));
                assert_eq!(refusal.login_rejected, status == 401);
                assert_eq!(refusal.problem.kind.as_deref(), Some("x/gone"));
                assert_eq!(refusal.problem.detail.as_deref(), Some("No"));
                assert_eq!(refusal.problem.reason.as_deref(), Some("admin"));
            }
            for (content_type, body, unreadable) in [
                ("", PROBLEM, false),
                ("application/json", "", false),
                ("application/json", "[]", false),
                ("application/json", "null", false),
                ("text/html", PROBLEM, true),
                ("text/plain", "Unauthorized", true),
                ("application/json", "{", true),
            ] {
                let refusal = refusal(&answer(status, content_type, body.as_bytes()));
                assert_eq!(refusal.unreadable, unreadable, "{content_type} {body}");
                assert_eq!(refusal.login_rejected, status == 401);
                assert_eq!(refusal.problem, Problem::default());
            }
        }
        for status in [303, 307, 403, 404, 500, 503] {
            for (content_type, body) in [
                ("application/json", PROBLEM),
                ("text/html", "<html>"),
                ("", ""),
            ] {
                let refusal = refusal(&answer(status, content_type, body.as_bytes()));
                assert_eq!((refusal.status, refusal.unreadable), (status, false));
                assert!(!refusal.login_rejected);
                assert_eq!(refusal.problem, Problem::default());
            }
        }
        let mut elsewhere = answer(401, "application/json", PROBLEM.as_bytes());
        elsewhere.same_server = false;
        assert!(!refusal(&elsewhere).login_rejected);
    }

    /// Such as a proxy's page while the server is down. Signing out goes on after it (`SiloClient.SignOutAsync`).
    #[test]
    fn a_server_that_stayed_busy_refuses_whatever_it_says() {
        for stayed_busy in [false, true] {
            let mut page = answer(503, "text/html", b"<html>");
            page.stayed_busy = stayed_busy;
            let Err(ApiError::Refused(refusal)) = accept(&page, &[503]) else {
                panic!("no refusal");
            };
            assert_eq!((refusal.status, refusal.unreadable), (503, !stayed_busy));
            assert_eq!(refusal.problem, Problem::default());
        }
    }

    #[test]
    fn an_odd_field_costs_only_itself() {
        let body = br#"{ "text": "x", "none": null, "cut": "\ud800", "half": 1.5,
            "list": [{ "id": 1 }, null, 7, { "id": "2" }], "ids": ["1", null, 2, "3"], "object": {} }"#;
        let document = read(&answer(200, "application/json", body), &[]);
        let document = document.ok().flatten().unwrap();
        assert_eq!(document.get::<String>("text").as_deref(), Some("x"));
        for name in ["none", "cut", "half", "text", "gone"] {
            assert_eq!(document.get::<i64>(name), None, "{name}");
        }
        assert_eq!(document.get::<String>("cut"), None);
        let ids: Vec<Option<i64>> = document.list("list").iter().map(|e| e.get("id")).collect();
        assert_eq!(ids, [Some(1), None, None, None]);
        let text = |value: &str| Some(value.to_owned());
        assert_eq!(
            document.texts("ids"),
            Some(vec![text("1"), None, None, text("3")])
        );
        assert_eq!(document.texts("object"), Some(Vec::new()));
        assert_eq!(document.texts("none"), None);
        for name in ["object", "text", "none", "gone"] {
            assert!(document.list(name).is_empty(), "{name}");
        }
        for (name, is_there) in [("object", true), ("text", true), ("none", false)] {
            let object = document.object(name);
            assert_eq!(object.is_some(), is_there, "{name}");
            assert_eq!(object.unwrap_or_default().get::<i64>("id"), None);
        }
        for (text, name) in [
            ("on", Some("on")),
            (" ON ", Some("on")),
            ("o n", None),
            ("", None),
        ] {
            let document = Document(serde_json::json!({ "state": text }));
            assert_eq!(document.one_of("state", &["off", "on"]), name, "{text}");
        }
        assert_eq!(document.one_of("list", &["on"]), None);
        let list = read(&answer(200, "application/json", b"[1]"), &[]);
        assert_eq!(list.ok().flatten().unwrap().get::<i64>("id"), None);
    }
}
