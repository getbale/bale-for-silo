//! What the comparison with C# (HomeSectionsFeedTests.cs) does not see.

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

#[test]
fn both_lists_are_read_at_once() {
    let server = together(2, &[ROWS_PATH, OVERRIDES_PATH], |_| {
        ok(json!({ "items": [{ "id": "a" }] }))
    });
    let (layout, mut requests) = asked(&server, load);
    let layout = layout.unwrap();
    assert_eq!(layout["rows"][0]["id"], "a");
    assert_eq!(layout["saved"][0]["id"], "a");
    requests.sort();
    let paths = [ROWS_PATH, OVERRIDES_PATH];
    assert_eq!(requests, paths.map(|path| format!("GET {path}?scope=home")));
}

/// The generated client wrote a date, an id and some numbers of a config another way, and so sent them back changed.
#[test]
fn a_config_is_what_the_server_wrote() {
    let server = with_row(
        r#"{ "id": "a", "config": { "since": "2024-12-25", "id": "7F0E1C1A-0000-4000-8000-00000000000A",
            "least": 1.50, "most": 1e2, "huge": 123456789012345678901234567890 } }"#,
    );
    let (layout, _) = asked(&server, load);
    assert_eq!(
        layout.unwrap()["rows"][0]["config"],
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
        let (layout, _) = asked(&with_row(row), load);
        assert!(matches!(layout, Err(ApiError::Unreadable)), "{row}");
    }
}

#[test]
fn a_row_without_an_id_of_its_own_is_refused() {
    for row in [
        r#"{ "id": "" }"#,
        r#"{ "title": "A" }"#,
        r#"{ "id": "a" }, { "id": "a" }"#,
    ] {
        let (layout, _) = asked(&with_row(row), load);
        assert!(matches!(layout, Err(ApiError::Invalid(_))), "{row}");
    }
    let (layout, _) = asked(&with_row(r#"{ "id": "a" }, { "id": "A" }"#), load);
    assert_eq!(layout.unwrap()["rows"].as_array().unwrap().len(), 2);
}

#[test]
fn a_rejected_login_ends_the_read() {
    for rejected in [ROWS_PATH, OVERRIDES_PATH] {
        let server = TestServer::start(move |request| match request.path() == rejected {
            true => Reply::status(401),
            false => ok(json!({ "items": [] })),
        });
        let (layout, _) = asked(&server, load);
        assert!(layout.is_err_and(|error| error.is_login_rejected()));
    }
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
    let set = arguments(json!({ "overrides": overrides }));
    let none = arguments(json!({ "overrides": [] }));
    save(api(&server, &Stop::default()), &set).unwrap();
    save(api(&server, &Stop::default()), &none).unwrap();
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
    let set = arguments(json!({ "overrides": [entry("o1", json!("{"))] }));
    let (saved, asked) = asked(&server, |api| save(api, &set));
    assert!(matches!(saved, Err(ApiError::Unreadable)));
    assert!(asked.is_empty());
}
