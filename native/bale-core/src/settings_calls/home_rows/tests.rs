use serde::Deserialize;
use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::grid_calls::tests::together;
use crate::landing_calls::tests::{api, ok};
use crate::settings_calls::tests::{arguments, asked};
use crate::test_http::{Reply, TestServer};

const ROWS_PATH: &str = "/api/v2/profile/sections/settings";
const OVERRIDES_PATH: &str = "/api/v2/profile/sections";

/// A server with this one row, as it wrote it.
fn with_row(row: &'static str) -> TestServer {
    TestServer::start(move |request| match request.path() {
        ROWS_PATH => Reply::ok(format!("{{\"items\":[{row}]}}").into_bytes()),
        _ => ok(json!({ "items": [] })),
    })
}

fn read(server: &TestServer) -> Result<HomeLayout, ApiError> {
    load(api(server, &Stop::default()))
}

#[test]
fn both_lists_are_read_at_once() {
    let server = together(2, &[ROWS_PATH, OVERRIDES_PATH], |_| {
        ok(json!({ "items": [{ "id": "a" }] }))
    });
    let layout = read(&server).unwrap();
    assert_eq!(layout.rows[0].id, "a");
    assert_eq!(layout.saved[0].id, "a");
    let requests = server.requests().into_iter();
    let mut requests: Vec<_> = requests
        .map(|request| format!("{} {}", request.method, request.target))
        .collect();
    requests.sort();
    let paths = [ROWS_PATH, OVERRIDES_PATH];
    assert_eq!(requests, paths.map(|path| format!("GET {path}?scope=home")));
}

/// The app's first client wrote a date, an id and some numbers of a config another way, and so sent them back changed.
#[test]
fn a_config_is_what_the_server_wrote() {
    let server = with_row(
        r#"{ "id": "a", "config": { "since": "2024-12-25", "id": "7F0E1C1A-0000-4000-8000-00000000000A",
            "least": 1.50, "most": 1e2, "huge": 123456789012345678901234567890 } }"#,
    );
    assert_eq!(
        read(&server).unwrap().rows[0].config.as_deref().unwrap(),
        r#"{"huge":123456789012345678901234567890,"id":"7F0E1C1A-0000-4000-8000-00000000000A","least":1.50,"most":1e2,"since":"2024-12-25"}"#
    );
}

/// The next save would take the value from the server.
#[test]
fn a_layout_with_a_value_that_would_be_lost_is_refused() {
    for row in [
        r#"{ "id": "a", "config": { "n": 1e400 } }"#,
        r#"{ "id": "a", "config": { "text": "\ud800" } }"#,
        r#"{ "id": "a", "title": "\ud800" }"#,
    ] {
        let layout = read(&with_row(row));
        assert!(matches!(layout, Err(ApiError::Unreadable)), "{row}");
    }
}

#[test]
fn a_saved_change_with_a_value_that_would_be_lost_is_refused() {
    for config in [r#"{ "n": 1e400 }"#, r#"{ "text": "\ud800" }"#] {
        let server = TestServer::start(move |request| match request.path() {
            ROWS_PATH => ok(json!({ "items": [] })),
            _ => Reply::ok(
                format!(r#"{{ "items": [{{ "id": "o", "user_config": {config} }}] }}"#)
                    .into_bytes(),
            ),
        });
        let layout = read(&server);
        assert!(matches!(layout, Err(ApiError::Unreadable)), "{config}");
    }
}

#[test]
fn a_row_without_an_id_of_its_own_is_refused() {
    for row in [
        r#"{ "id": "" }"#,
        r#"{ "title": "A" }"#,
        r#"{ "id": "a" }, { "id": "a" }"#,
    ] {
        let layout = read(&with_row(row));
        assert!(matches!(layout, Err(ApiError::Invalid(_))), "{row}");
    }
    let layout = read(&with_row(r#"{ "id": "a" }, { "id": "A" }"#));
    assert_eq!(layout.unwrap().rows.len(), 2);
}

#[test]
fn a_rejected_login_ends_the_read() {
    for rejected in [ROWS_PATH, OVERRIDES_PATH] {
        let server = TestServer::start(move |request| match request.path() == rejected {
            true => Reply::status(401),
            false => ok(json!({ "items": [] })),
        });
        assert!(read(&server).is_err_and(|error| error.is_login_rejected()));
    }
}

fn sent(server: &TestServer, overrides: Value) -> Result<(), ApiError> {
    let overrides: Vec<Override> = arguments(overrides);
    save(api(server, &Stop::default()), &overrides)
}

fn entry(id: &str, config: Value) -> Value {
    json!({ "id": id, "section_id": "", "position": null, "hidden": false, "removed": false, "section_type": "",
        "title": "", "featured": null, "item_limit": null, "is_user_added": true, "user_section_type": "mood",
        "user_title": "é", "config": null, "user_config": config })
}

#[test]
fn a_save_sends_only_what_is_there() {
    let server = TestServer::start(|_| Reply::status(204));
    let mut admin = entry("o2", Value::Null);
    admin["section_id"] = json!("s1");
    admin["position"] = json!(0);
    let overrides = json!([entry("o1", json!(r#"{"b":1.50,"a":1e2}"#)), admin]);
    sent(&server, overrides).unwrap();
    sent(&server, json!([])).unwrap();
    let (_, asked) = asked(&server, reset);
    assert_eq!(
        asked,
        [
            concat!(
                r#"PUT /api/v2/profile/sections?scope=home {"overrides":[{"hidden":false,"id":"o1","is_user_added":true,"#,
                r#""removed":false,"section_type":"","title":"","user_config":{"b":1.50,"a":1e2},"user_section_type":"mood","#,
                r#""user_title":"é"},{"hidden":false,"id":"o2","is_user_added":true,"position":0,"removed":false,"#,
                r#""section_id":"s1","section_type":"","title":"","user_section_type":"mood","user_title":"é"}]}"#
            ),
            r#"PUT /api/v2/profile/sections?scope=home {"overrides":[]}"#,
            "DELETE /api/v2/profile/sections?scope=home",
        ]
    );
}

#[test]
fn a_config_that_is_no_json_is_not_sent() {
    let server = TestServer::start(|_| Reply::status(204));
    let saved = sent(&server, json!([entry("o1", json!("{"))]));
    assert!(matches!(saved, Err(ApiError::Unreadable)));
    assert!(server.requests().is_empty());
}

/// The app's first version (HomeSectionsFeed.cs) read these layouts and saved their changes as they were.
#[derive(Deserialize)]
struct Recorded {
    /// The two answers' bodies.
    rows: String,
    overrides: String,
    /// None for a layout it refused.
    read: Option<RecordedLayout>,
    /// The body of the save.
    sent: Option<String>,
}

#[derive(Deserialize)]
struct RecordedLayout {
    rows: Vec<Row>,
    saved: Vec<Override>,
}

#[test]
fn odd_layouts_are_read_and_saved_as_the_first_version_did() {
    let recorded = include_str!("../../../tests/fixtures/home-rows-answers.json");
    let recorded: Vec<Recorded> = serde_json::from_str(recorded).unwrap();
    assert_eq!(recorded.len(), 50);
    for (number, case) in recorded.into_iter().enumerate() {
        let (rows, overrides) = (case.rows, case.overrides);
        let server = TestServer::start(move |request| match request.method.as_str() {
            "GET" if request.path() == ROWS_PATH => Reply::ok(rows.clone().into_bytes()),
            "GET" => Reply::ok(overrides.clone().into_bytes()),
            _ => Reply::status(204),
        });
        let layout = read(&server);
        let Some(first) = case.read else {
            assert!(layout.is_err(), "{number}");
            continue;
        };
        let layout = layout.unwrap();
        assert_eq!(layout.rows, first.rows, "{number}");
        assert_eq!(layout.saved, first.saved, "{number}");
        save(api(&server, &Stop::default()), &layout.saved).unwrap();
        let body = server.requests().pop().unwrap().body;
        let body: Value = serde_json::from_slice(&body).unwrap();
        let sent: Value = serde_json::from_str(&case.sent.unwrap()).unwrap();
        assert_eq!(body, sent, "{number}");
    }
}

/// The first version couldn't save such a layout.
#[test]
fn a_config_with_an_empty_name_is_saved_too() {
    let server = TestServer::start(|request| match request.method.as_str() {
        "GET" if request.path() == ROWS_PATH => ok(json!({ "items": [] })),
        "GET" => ok(json!({ "items": [{ "id": "o1", "config": { "b": 1, "": 5 } }] })),
        _ => Reply::status(204),
    });
    let saved = read(&server).unwrap().saved;
    assert_eq!(saved[0].config.as_deref(), Some(r#"{"":5,"b":1}"#));
    save(api(&server, &Stop::default()), &saved).unwrap();
    let body = String::from_utf8(server.requests().pop().unwrap().body).unwrap();
    assert!(body.contains(r#""config":{"":5,"b":1}"#), "{body}");
}

#[test]
fn every_call_says_when_the_server_refuses_it() {
    for status in [403, 404, 422, 500] {
        let server = TestServer::start(move |_| Reply::status(status));
        assert!(read(&server).is_err(), "{status}");
        assert!(sent(&server, json!([])).is_err(), "{status}");
        let reset = reset(api(&server, &Stop::default()));
        assert!(reset.is_err(), "{status}");
    }
}

/// Nothing of a write's answer is read.
#[test]
fn a_page_of_a_proxy_is_no_layout_but_ends_a_save() {
    for odd in [ROWS_PATH, OVERRIDES_PATH] {
        let server = TestServer::start(move |request| {
            if request.method != "GET" || request.path() == odd {
                return Reply::ok("<html>".into());
            }
            ok(json!({ "items": [{ "id": "a" }] }))
        });
        assert!(read(&server).is_err(), "{odd}");
        sent(&server, json!([])).unwrap();
        reset(api(&server, &Stop::default())).unwrap();
    }
}

#[test]
fn an_empty_answer_is_an_empty_layout() {
    let server = TestServer::start(|_| Reply::ok(Vec::new()));
    let layout = read(&server).unwrap();
    assert!(layout.rows.is_empty() && layout.saved.is_empty());
}
