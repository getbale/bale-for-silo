//! What a request to the Silo API may cost: how often it is sent, where to, for how long and for how much of an answer.

use std::time::Duration;

/// How a request is sent, and how much of its answer is read.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// How long it may take, with its repeats and redirects.
    pub limit: Duration,
    pub repeat: Repeat,
    /// Goes on to where the server sends it. Otherwise the redirect is the answer.
    pub redirects: bool,
    /// The largest decoded answer. A larger one is a failure, or ends there with `cut`.
    pub max_answer: usize,
    pub cut: bool,
}

/// When a request is sent again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    Never,
    /// When the connection breaks before an answer, if its method is safe to repeat (`http_request::execute`).
    WhenLost,
    /// Also when the server is busy (`http::retry_delay`).
    WhenLostOrBusy,
}

impl Rules {
    /// As the C# client sends everything.
    pub const USUAL: Rules = Rules {
        // HttpClient's own limit.
        limit: Duration::from_secs(100),
        repeat: Repeat::WhenLostOrBusy,
        redirects: true,
        // `RustHttpHandler.MaxBodyBytes`.
        max_answer: 64 * 1024 * 1024,
        cut: false,
    };
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the calls of docs/rust-port.md's step 5c use them"
    )
)]
impl Rules {
    /// For a change that must not be made twice: one request, whatever becomes of it.
    pub const ONCE: Rules = Rules {
        repeat: Repeat::Never,
        ..Rules::USUAL
    };
    /// For the sign-in page: what it asks and says is for this server alone.
    pub const NO_REDIRECTS: Rules = Rules {
        redirects: false,
        ..Rules::USUAL
    };
    /// For a password: one request, to this server alone.
    pub const LOGIN: Rules = Rules {
        redirects: false,
        ..Rules::ONCE
    };
    /// For what a server tells everyone: soon, or not at all.
    pub const PUBLIC: Rules = Rules {
        limit: Duration::from_secs(6),
        repeat: Repeat::WhenLost,
        ..Rules::USUAL
    };
    /// For an address that may be anything (LanServerProbe): it can't send Bale elsewhere or keep it busy.
    pub const UNKNOWN_SERVER: Rules = Rules {
        redirects: false,
        max_answer: 64 * 1024,
        cut: true,
        ..Rules::PUBLIC
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Answer, Api, ApiError, Stop};
    use crate::http_request::Failure;
    use crate::test_http::{Reply, TestServer};

    fn send(
        server: &TestServer,
        rules: &Rules,
        method: &str,
        path: &str,
    ) -> Result<Answer, ApiError> {
        let api = Api {
            server: &server.base,
            headers: &[],
            stop: &Stop::default(),
        };
        let body = if matches!(method, "GET" | "DELETE") {
            ""
        } else {
            "{}"
        };
        api.answer(rules, method, path, &[], body.as_bytes())
    }

    fn reply(status: u16, name: &str, value: &str) -> Reply {
        Reply::Full {
            status,
            headers: vec![(name.into(), value.into())],
            body: Vec::new(),
        }
    }

    #[test]
    fn a_request_is_sent_as_often_as_its_rules_say() {
        let server = TestServer::start(|request| match request.path() {
            "/busy" => reply(503, "Retry-After", "0"),
            "/limited" => reply(429, "Retry-After", "0"),
            "/down" => Reply::status(502),
            _ => Reply::Drop,
        });
        let methods = ["GET", "PUT", "DELETE", "POST", "PATCH"];
        // A busy server, a broken one, and a connection that breaks: for a method that is safe to repeat, and for others.
        for (rules, busy, safe, unsafe_) in [
            (Rules::USUAL, 4, 2, 1),
            (Rules::NO_REDIRECTS, 4, 2, 1),
            (Rules::ONCE, 1, 1, 1),
            (Rules::LOGIN, 1, 1, 1),
            (Rules::PUBLIC, 1, 2, 1),
            (Rules::UNKNOWN_SERVER, 1, 2, 1),
        ] {
            for (index, method) in methods.into_iter().enumerate() {
                let lost = if index < 3 { safe } else { unsafe_ };
                for (path, status, count) in [
                    ("/busy", Some(503), busy),
                    ("/limited", Some(429), busy),
                    ("/down", Some(502), 1),
                    ("/lost", None, lost),
                ] {
                    let before = server.requests().len();
                    let answer = send(&server, &rules, method, path);
                    let sent = server.requests().len() - before;
                    assert_eq!(sent, count, "{method} {path} {rules:?}");
                    match answer {
                        Ok(answer) => {
                            assert_eq!(Some(answer.response.status), status);
                            assert_eq!(answer.stayed_busy, count > 1);
                        }
                        Err(error) => {
                            assert!(matches!(error, ApiError::NoAnswer(Failure::Lost)));
                            assert_eq!(status, None);
                        }
                    }
                }
            }
        }
        let before = server.requests().len();
        let api = Api {
            server: &server.base,
            headers: &[],
            stop: &Stop::default(),
        };
        let refused = api.post_once("/busy", &[("a", "1")], b"{}");
        assert!(matches!(refused, Err(ApiError::Refused(refusal)) if refusal.status == 503));
        let sent = &server.requests()[before..];
        assert_eq!(sent.len(), 1);
        assert_eq!(
            (&*sent[0].method, &*sent[0].target, &*sent[0].body),
            ("POST", "/busy?a=1", &b"{}"[..])
        );
    }

    #[test]
    fn a_redirect_is_followed_or_is_the_answer() {
        let other = TestServer::start(|_| Reply::ok(b"other".to_vec()));
        let away = format!("{}/away", other.base);
        let server = TestServer::start(move |request| match request.path() {
            "/moved" => reply(307, "Location", "/here"),
            "/left" => reply(302, "Location", &away),
            _ => Reply::ok(b"here".to_vec()),
        });
        for rules in [Rules::USUAL, Rules::ONCE, Rules::PUBLIC] {
            let answer = send(&server, &rules, "GET", "/moved").unwrap();
            assert_eq!(
                (&*answer.response.body, answer.same_server),
                (&b"here"[..], true)
            );
            let answer = send(&server, &rules, "GET", "/left").unwrap();
            assert_eq!(
                (&*answer.response.body, answer.same_server),
                (&b"other"[..], false)
            );
        }
        assert_eq!(other.requests().len(), 3);
        for rules in [Rules::NO_REDIRECTS, Rules::LOGIN, Rules::UNKNOWN_SERVER] {
            for (path, status) in [("/moved", 307), ("/left", 302)] {
                for method in ["GET", "POST"] {
                    let before = server.requests().len();
                    let answer = send(&server, &rules, method, path).unwrap();
                    assert_eq!((answer.response.status, answer.same_server), (status, true));
                    assert_eq!(server.requests().len() - before, 1);
                }
            }
        }
        assert_eq!(other.requests().len(), 3);
    }

    #[test]
    fn an_answer_ends_at_its_limits() {
        const KIB_64: usize = 64 * 1024;
        let server = TestServer::start(|request| match request.path() {
            "/slow" => Reply::Stalled {
                body: vec![1, 2],
                sent: 1,
                hold: Duration::from_secs(1),
            },
            path => Reply::ok(vec![b'x'; path[1..].parse().unwrap()]),
        });
        for (length, kept, cut) in [(KIB_64, KIB_64, false), (KIB_64 + 1, KIB_64, true)] {
            let path = format!("/{length}");
            let answer = send(&server, &Rules::UNKNOWN_SERVER, "GET", &path).unwrap();
            let response = answer.response;
            assert_eq!((response.body.len(), response.truncated), (kept, cut));
        }
        let small = Rules {
            max_answer: 3,
            ..Rules::USUAL
        };
        assert!(matches!(
            send(&server, &small, "GET", "/4"),
            Err(ApiError::NoAnswer(Failure::TooLarge))
        ));

        assert_eq!(Rules::USUAL.limit, Duration::from_secs(100));
        for rules in [Rules::PUBLIC, Rules::UNKNOWN_SERVER] {
            assert_eq!(rules.limit, Duration::from_secs(6));
            let short = Rules {
                limit: Duration::from_millis(100),
                ..rules
            };
            assert!(matches!(
                send(&server, &short, "GET", "/slow"),
                Err(ApiError::NoAnswer(Failure::Timeout))
            ));
        }
    }
}
