use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::skip_markers::MarkerKind;
use crate::test_http::{Reply, Request, TestServer};

/// In every body that is sent and every answer below, so that no failure may contain it.
const SECRET: &str = "s3cret";
const SESSION: &str = "s/1 é";
const SESSION_PATH: &str = "/api/v2/playback/s%2F1%20%C3%A9";

fn reply(status: u16, content_type: &str, body: &str) -> Reply {
    answered(status, &[("content-type", content_type)], body)
}

fn answered(status: u16, headers: &[(&str, &str)], body: &str) -> Reply {
    let headers = headers.iter();
    Reply::Full {
        status,
        headers: headers
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.as_bytes().to_vec(),
    }
}

fn arguments<T: serde::de::DeserializeOwned>(arguments: Value) -> T {
    serde_json::from_value(arguments).ok().unwrap()
}

fn json<T: serde::Serialize>(result: Result<T, ApiError>) -> Result<Value, ApiError> {
    result.map(|result| serde_json::to_value(result).unwrap())
}

fn body() -> String {
    json!({ "client_features": [SECRET] }).to_string()
}

/// Each call by its name, with `SECRET` in all it can be given.
fn call(name: &str, server: &str) -> Result<Value, ApiError> {
    let stop = Stop::default();
    let headers = [("Authorization".to_owned(), format!("Bearer {SECRET}"))];
    let api = Api {
        server,
        headers: &headers,
        stop: &stop,
    };
    let start = json!({ "body": body() });
    let session = json!({ "session": SESSION, "body": body() });
    match name {
        "playback.capabilities" => json(session::capabilities(api)),
        "playback.start" => json(session::start(api, &arguments(start))),
        "playback.replan" => json(session::replan(api, &arguments(session))),
        "playback.progress" => json(session::progress(api, &arguments(session))),
        "playback.stop" => json(session::stop(api, &arguments(session))),
        "playback.markers" => {
            let markers = markers::of_file(api, &arguments(json!({ "file": SESSION })))?;
            Ok(markers.map_or(Value::Null, |markers| json!(format!("{markers:?}"))))
        }
        "playback.connection" => json(connection::state(api)),
        "playback.speed_test" => json(connection::speed_test(
            api,
            &arguments(
                json!({ "address": format!("{server}/probe?key={SECRET}"), "quick": true, "target_kbps": null }),
            ),
        )),
        "playback.speed_report" => json(connection::report_speed(api, &arguments(start))),
        "playback.reset_limit" => json(connection::reset_limit(api)),
        "playback.route_event" => json(connection::report_route(api, &arguments(start))),
        _ => unreachable!("{name}"),
    }
}

/// A call's request, and how often it may be sent.
struct Call {
    name: &'static str,
    method: &'static str,
    target: String,
    body: String,
    /// To a server that is busy, and over a connection that breaks before an answer.
    sent: (usize, usize),
    problems: Problems,
}

/// Which failures are read as problem documents.
#[derive(Clone, Copy, PartialEq)]
enum Problems {
    /// All of them.
    Every,
    /// Those that openapi.json lists.
    Listed,
    /// All of them, but a page in one's place is no different from an empty answer.
    Lenient,
}

fn calls() -> [Call; 11] {
    use Problems::{Every, Lenient, Listed};
    let call = |name, method, target: &str, body, sent, problems| Call {
        name,
        method,
        target: target.to_owned(),
        body,
        sent,
        problems,
    };
    let session = |end: &str| format!("{SESSION_PATH}{end}");
    let none = String::new;
    [
        call(
            "playback.capabilities",
            "GET",
            "/api/v2/playback/capabilities",
            none(),
            (4, 2),
            Listed,
        ),
        call(
            "playback.start",
            "POST",
            "/api/v2/playback/start",
            body(),
            (1, 1),
            Every,
        ),
        call(
            "playback.replan",
            "POST",
            &session("/replan"),
            body(),
            (1, 1),
            Every,
        ),
        call(
            "playback.progress",
            "POST",
            &session("/progress"),
            body(),
            (1, 1),
            Every,
        ),
        call(
            "playback.stop",
            "DELETE",
            &session(""),
            body(),
            (1, 1),
            Listed,
        ),
        call(
            "playback.markers",
            "GET",
            "/api/v2/markers/files/s%2F1%20%C3%A9",
            none(),
            (4, 2),
            Listed,
        ),
        call(
            "playback.connection",
            "GET",
            "/api/v2/playback/connection",
            none(),
            (4, 2),
            Lenient,
        ),
        // Its download asks once more when the connection broke (speed_test.rs).
        call(
            "playback.speed_test",
            "GET",
            "/probe?key=s3cret",
            none(),
            (1, 2),
            Lenient,
        ),
        call(
            "playback.speed_report",
            "POST",
            "/api/v2/playback/bandwidth-probe/results",
            body(),
            (4, 1),
            Lenient,
        ),
        call(
            "playback.reset_limit",
            "DELETE",
            "/api/v2/playback/connection/learned-limit",
            none(),
            (4, 2),
            Lenient,
        ),
        call(
            "playback.route_event",
            "POST",
            "/api/v2/playback/route-events",
            body(),
            (1, 1),
            Lenient,
        ),
    ]
}

/// What `call` gives with this answer, and the requests it made.
fn answer_to(
    call: &Call,
    reply: impl Fn() -> Reply + Send + Sync + 'static,
) -> (Result<Value, ApiError>, Vec<Request>) {
    let server = TestServer::start(move |_| reply());
    let result = self::call(call.name, &server.base);
    (result, server.requests())
}

fn refusal(call: &Call, reply: impl Fn() -> Reply + Send + Sync + 'static) -> crate::api::Refusal {
    match answer_to(call, reply).0 {
        Err(ApiError::Refused(refusal)) => refusal,
        _ => panic!("{} was not refused", call.name),
    }
}

#[test]
fn each_call_makes_its_one_request() {
    for call in calls() {
        let (result, requests) = answer_to(&call, || reply(200, "application/json", "{}"));
        assert!(result.is_ok(), "{}", call.name);
        assert_eq!(requests.len(), 1, "{}", call.name);
        let request = &requests[0];
        assert_eq!(
            (&*request.method, &*request.target),
            (call.method, &*call.target)
        );
        assert_eq!(request.body, call.body.as_bytes(), "{}", call.name);
        let sent = |name: &str| {
            let mut headers = request.headers.iter();
            let header = headers.find(|(key, _)| key.eq_ignore_ascii_case(name));
            header.map(|(_, value)| value.as_str())
        };
        assert_eq!(sent("accept"), Some("application/json"));
        assert_eq!(sent("authorization"), Some("Bearer s3cret"));
        let content_type = (!call.body.is_empty()).then_some("application/json");
        assert_eq!(sent("content-type"), content_type, "{}", call.name);
        let is_test = call.name == "playback.speed_test";
        assert_eq!(
            sent("cache-control"),
            is_test.then_some("no-store, no-cache")
        );
        assert_eq!(sent("accept-encoding") == Some("identity"), is_test);
    }
}

/// A start, a replan or a stop that is sent twice could play twice or end the wrong play.
#[test]
fn a_call_is_sent_as_often_as_it_may() {
    for call in calls() {
        let (busy, lost) = call.sent;
        for status in [429, 503, 504] {
            let (result, requests) =
                answer_to(&call, move || answered(status, &[("Retry-After", "0")], ""));
            assert_eq!(requests.len(), busy, "{} {status}", call.name);
            let has_time = !(call.name == "playback.speed_test" && status == 429);
            assert_eq!(result.is_err(), has_time, "{} {status}", call.name);
        }
        // The login's renewal is C#'s: here a 401 is always the end.
        for status in [401, 500, 502] {
            let (result, requests) = answer_to(&call, move || Reply::status(status));
            assert_eq!(requests.len(), 1, "{} {status}", call.name);
            let error = result.err().unwrap();
            assert_eq!(error.is_login_rejected(), status == 401, "{}", call.name);
        }
        let (result, requests) = answer_to(&call, || Reply::Drop);
        assert_eq!(requests.len(), lost, "{}", call.name);
        assert!(
            matches!(result, Err(ApiError::NoAnswer(_))),
            "{}",
            call.name
        );
    }
}

#[test]
fn an_answer_without_a_body_is_none() {
    for call in calls() {
        let (result, _) = answer_to(&call, || Reply::status(204));
        match call.name {
            "playback.connection" => assert!(matches!(result, Err(ApiError::Unreadable))),
            "playback.speed_test" => assert_eq!(result.unwrap()["report"]["result"], Value::Null),
            name => assert_eq!(result.unwrap(), Value::Null, "{name}"),
        }
    }
}

#[test]
fn a_call_gives_what_bale_reads() {
    let answer = json!({
        "allowed": true, "state": " Not_Configured ", "protocol_versions": [2, null, 3], "features": ["f", 7],
        "installation_id": "i", "deliveries": [SECRET], "bandwidth_probe_url": "/probe", "bandwidth_probe_automatic": false,
        "bandwidth_probe_target_kbps": 25000, "bandwidth_probe_max_age_seconds": 60.5,
        "outcome": "playback", "session_id": "s", "protocol_version": 3, "playback_plan": { "plan_id": "p" },
        "stop_id": "x", "history_id": SECRET, "accepted": { "sequence": 4, "position": 12, "is_paused": true, "more": 1 },
    });
    let get = |name| {
        let answer = answer.to_string();
        let calls = calls();
        let call = calls.iter().find(|call| call.name == name).unwrap();
        answer_to(call, move || reply(200, "application/json", &answer))
            .0
            .ok()
            .unwrap()
    };
    assert_eq!(
        get("playback.capabilities"),
        json!({
            "allowed": true, "state": "not_configured", "protocol_versions": [2, null, 3], "features": ["f", null],
            "installation_id": "i", "bandwidth_probe_url": "/probe", "bandwidth_probe_automatic": false,
            "bandwidth_probe_target_kbps": 25000, "bandwidth_probe_max_age_seconds": null,
        })
    );
    for name in ["playback.start", "playback.replan"] {
        let decision = get(name);
        assert_eq!(
            (&decision["outcome"], &decision["session_id"]),
            (&json!("playback"), &json!("s"))
        );
        assert_eq!(decision["playback_plan"]["plan_id"], "p");
        assert_eq!(decision["terminal"], Value::Null);
        assert_eq!(decision.get("protocol_version"), None);
    }
    for name in ["playback.progress", "playback.stop"] {
        let accepted = json!({ "sequence": 4, "position": 12.0, "is_paused": true });
        assert_eq!(
            get(name),
            json!({ "outcome": "playback", "stop_id": "x", "accepted": accepted })
        );
    }
    // C# reads this one itself.
    assert_eq!(get("playback.connection"), answer);
    for name in [
        "playback.speed_report",
        "playback.reset_limit",
        "playback.route_event",
    ] {
        assert_eq!(get(name), Value::Null);
    }
}

/// `PlaybackServerEnds` and `PlaybackSessionLoss` go by the type of a problem document, whatever its status.
#[test]
fn a_refusal_says_what_the_server_says() {
    let problem = json!({
        "type": "x/ended", "title": "Ended", "detail": "The play is over", "status": 1,
        "errors": [{ "location": "body.sequence", "code": "out_of_range", "value": SECRET }, null, { "code": 7 }],
    });
    let problem = problem.to_string();
    for call in calls() {
        for status in [400, 401, 404, 409, 410, 418, 429, 500, 503, 599] {
            if call.name == "playback.speed_test" && status == 429 {
                continue;
            }
            let body = problem.clone();
            let headers = [
                ("content-type", "application/problem+json"),
                ("Retry-After", "0"),
            ];
            let found = refusal(&call, move || answered(status, &headers, &body));
            assert_eq!(
                (found.status, found.unreadable),
                (status, false),
                "{}",
                call.name
            );
            let is_read = match call.problems {
                Problems::Every => true,
                Problems::Listed => {
                    ![410, 418, 599].contains(&status) && (status, call.method) != (409, "GET")
                }
                // Its download keeps no body.
                Problems::Lenient => call.name != "playback.speed_test",
            };
            let kind = is_read.then_some("x/ended");
            assert_eq!(
                found.problem.kind.as_deref(),
                kind,
                "{} {status}",
                call.name
            );
            let errors: Vec<_> = found
                .errors
                .iter()
                .map(|error| (error.location.as_deref(), error.code.as_deref()))
                .collect();
            let is_told = is_read && call.problems != Problems::Lenient;
            let expected = [
                (Some("body.sequence"), Some("out_of_range")),
                (None, None),
                (None, None),
            ];
            assert_eq!(
                errors,
                if is_told { &expected[..] } else { &[] },
                "{} {status}",
                call.name
            );

            let page = refusal(&call, move || {
                answered(
                    status,
                    &[("content-type", "text/html"), ("Retry-After", "0")],
                    "<p>",
                )
            });
            // A server that stayed busy refuses, whatever it says.
            let stayed_busy = matches!(status, 429 | 503) && call.sent.0 > 1;
            let is_lost = is_told && !stayed_busy;
            assert_eq!(
                (page.status, page.unreadable),
                (status, is_lost),
                "{} {status}",
                call.name
            );
            assert_eq!(page.problem, Default::default());
        }
    }
}

#[test]
fn no_failure_contains_a_secret() {
    // The server's own library repeats what it was sent when it refuses it.
    let refusal = json!({
        "type": "x/invalid", "title": "Invalid", "detail": "Look again", "status": 422,
        "errors": [{ "location": "body.client_features[0]", "code": "invalid", "value": SECRET, "message": SECRET }],
        "playback_plan": { "stream": { "url": SECRET } },
    });
    let refusal = refusal.to_string();
    let broken = format!(
        "{{\"playback_plan\": {{\"stream\": {{\"url\": \"{SECRET}\", \"headers\": {SECRET}"
    );
    let page = format!("<p>{SECRET}</p>");
    for call in calls() {
        for status in [400, 401, 403, 404, 410, 422, 500, 418] {
            for (content_type, body) in [
                ("application/problem+json", refusal.clone()),
                ("application/json", broken.clone()),
                ("text/html", page.clone()),
            ] {
                let (result, _) = answer_to(&call, move || reply(status, content_type, &body));
                assert_harmless(call.name, result);
            }
        }
        for (content_type, body) in [
            ("application/json", broken.clone()),
            ("text/html", page.clone()),
        ] {
            let (result, _) = answer_to(&call, move || reply(200, content_type, &body));
            match call.name {
                "playback.speed_report" | "playback.reset_limit" | "playback.route_event" => {
                    assert!(result.is_ok())
                }
                // It counts whatever comes.
                "playback.speed_test" => assert!(!result.unwrap().to_string().contains(SECRET)),
                name => assert_harmless(name, result),
            }
        }
        assert_harmless(call.name, answer_to(&call, || Reply::Drop).0);
    }
}

fn assert_harmless(name: &str, result: Result<Value, ApiError>) {
    let Err(error) = result else {
        panic!("{name} did not fail");
    };
    assert!(!format!("{error:?}").contains(SECRET), "{name}");
}

fn speed_test(server: &TestServer, address: &str) -> Result<Value, ApiError> {
    let headers = [("Authorization".to_owned(), format!("Bearer {SECRET}"))];
    let api = Api {
        server: &server.base,
        headers: &headers,
        stop: &Stop::default(),
    };
    let test = json!({ "address": address, "quick": true, "target_kbps": 1000 });
    json(connection::speed_test(api, &arguments(test)))
}

#[test]
fn a_speed_test_gives_its_reading_or_the_servers_wait() {
    let bytes = crate::meters::QUICK_BYTES as usize;
    let server = TestServer::start(move |request| match request.path() {
        "/probe" => Reply::ok(vec![7; bytes]),
        "/short" => Reply::ok(vec![7; 1024]),
        "/wait" => answered(429, &[("Retry-After", " 7 ")], "busy"),
        "/date" => answered(429, &[("Retry-After", "Sun, 06 Nov 1994 08:49:37 GMT")], ""),
        "/soon" => answered(429, &[("Retry-After", "soon")], ""),
        "/busy" => Reply::status(429),
        "/moved" => answered(302, &[("Location", "/probe")], ""),
        path => Reply::status(path[1..].parse().unwrap()),
    });
    let test = |path: &str| speed_test(&server, &format!("{}{path}", server.base));

    let whole = test("/probe?size=8").unwrap();
    assert_eq!(whole["retry_after_ms"], Value::Null);
    assert!(whole["report"]["result"]["kbps"].as_i64().unwrap() > 0);
    assert!(
        !whole["report"]["window_kbps"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(test("/short").unwrap()["report"]["result"], Value::Null);
    for (path, wait) in [
        ("/wait", json!(7000)),
        ("/date", json!(0)),
        ("/soon", Value::Null),
        ("/busy", Value::Null),
    ] {
        assert_eq!(
            test(path).unwrap(),
            json!({ "report": null, "retry_after_ms": wait }),
            "{path}"
        );
    }
    let before = server.requests().len();
    for (path, status) in [("/moved", 302), ("/401", 401), ("/404", 404), ("/503", 503)] {
        match test(path) {
            Err(ApiError::Refused(refusal)) => {
                assert_eq!(
                    (refusal.status, refusal.login_rejected),
                    (status, status == 401)
                );
            }
            _ => panic!("{path}"),
        }
    }
    assert_eq!(server.requests().len() - before, 4);
}

#[test]
fn a_speed_test_waits_as_long_as_the_server_says() {
    // As every client of silo-server does (its buffering-quality v1 vectors).
    let vectors = include_str!(
        "../../../../tests/Bale.Core.Tests/Fixtures/buffering-quality-v1-probe-vectors.json"
    );
    let vectors: Value = serde_json::from_str(vectors).unwrap();
    let wait = &vectors["probe_constants"]["PROBE_FIRST_BYTE_DEADLINE_MS"];
    assert_eq!(*wait, json!(connection::FIRST_BYTE_MS));
}

/// Its request carries the login.
#[test]
fn a_speed_test_stays_on_the_server() {
    let (server, other) = (
        TestServer::start(|_| Reply::ok(vec![7; 16])),
        TestServer::start(|_| Reply::ok(vec![7; 16])),
    );
    for address in [&*other.base, "/probe", "", "ftp://x/probe"] {
        assert!(
            matches!(speed_test(&server, address), Err(ApiError::Invalid(_))),
            "{address}"
        );
    }
    assert!(server.requests().is_empty() && other.requests().is_empty());
}

#[test]
fn a_file_has_every_marker_the_server_lists() {
    let read = |answer: Value| {
        let server =
            TestServer::start(move |_| reply(200, "application/json", &answer.to_string()));
        let api = Api {
            server: &server.base,
            headers: &[],
            stop: &Stop::default(),
        };
        let file = arguments(json!({ "file": "7" }));
        let markers = markers::of_file(api, &file).ok().flatten().unwrap();
        [
            MarkerKind::Intro,
            MarkerKind::Credits,
            MarkerKind::Recap,
            MarkerKind::Preview,
        ]
        .map(|kind| {
            let ranges = markers.ranges(kind).iter();
            ranges
                .map(|range| (range.start, range.end))
                .collect::<Vec<_>>()
        })
    };
    let first = json!({ "start_seconds": 1, "end_seconds": 9.5, "source": "x" });
    let occurrence = |kind: Value, start: Value, end: Value| json!({ "kind": kind, "start_seconds": start, "end_seconds": end });
    assert_eq!(
        read(json!({ "intro": first, "marker_segments": [
            occurrence(json!("credits"), json!(90.0), json!(95)),
            occurrence(json!("Credits "), json!(80), json!(85)),
            occurrence(json!("recap"), json!(0), json!(5)),
            occurrence(json!("trailer"), json!(0), json!(5)),
            occurrence(json!(null), json!(0), json!(5)),
            occurrence(json!("intro"), json!("1"), json!(5)),
            occurrence(json!("intro"), json!(5), json!(null)),
            occurrence(json!("preview"), json!(9), json!(3)),
            null, "intro",
        ] })),
        [
            vec![],
            vec![(80.0, 85.0), (90.0, 95.0)],
            vec![(0.0, 5.0)],
            vec![]
        ]
    );
    let one = [vec![(1.0, 9.5)], vec![], vec![], vec![]];
    assert_eq!(read(json!({ "intro": first })), one);
    assert_eq!(
        read(
            json!({ "intro": first, "marker_segments": null, "credits": { "start_seconds": 5 }, "recap": 7 })
        ),
        one
    );
    // An empty list says that there are none, also next to a field for one.
    for list in [json!([]), json!({}), json!("none")] {
        assert_eq!(
            read(json!({ "intro": first, "marker_segments": list })),
            [vec![], vec![], vec![], vec![]]
        );
    }
}
