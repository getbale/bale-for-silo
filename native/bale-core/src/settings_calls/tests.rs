use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::subtitle_appearance::Appearance;
use crate::test_http::{Reply, TestServer};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// The call's answer as C# gets it, and what it asked.
pub fn asked<T: Serialize>(
    server: &TestServer,
    call: impl Fn(Api) -> Result<T, ApiError>,
) -> (Result<Value, ApiError>, Vec<String>) {
    let answer = call(api(server, &Stop::default()));
    let requests = server.requests();
    let asked = requests.iter().map(|request| {
        let body = String::from_utf8_lossy(&request.body);
        format!("{} {} {body}", request.method, request.target)
    });
    let answer = answer.map(|answer| serde_json::to_value(answer).unwrap());
    (
        answer,
        asked.map(|text| text.trim_end().to_owned()).collect(),
    )
}

pub fn arguments<T: DeserializeOwned>(json: Value) -> T {
    serde_json::from_value(json).unwrap()
}

const EVERY_PLAYBACK_KEY: &str = "GET /api/v2/settings/values/effective?keys=playback.auto_play_next\
    &keys=playback.next_up_prompt_seconds&keys=playback.intro_skip_mode&keys=playback.auto_skip_credits\
    &keys=playback.buffering_quality_mode";

#[test]
fn the_playback_settings_come_with_who_set_them() {
    let server = TestServer::start(|_| {
        ok(json!({ "items": [
            { "key": "playback.auto_play_next", "value": false, "scope": "profile_device" },
            { "key": "playback.next_up_prompt_seconds", "value": 300, "scope": "profile" },
            { "key": "playback.intro_skip_mode", "value": "never", "scope": "profile_device" },
            { "key": "playback.auto_skip_credits", "value": "True", "scope": "server" },
            { "key": "playback.buffering_quality_mode", "value": "ask" },
            { "key": "playback.auto_play_next", "value": true, "scope": "profile" },
        ] }))
    });
    let (answer, asked) = asked(&server, playback);
    assert_eq!(
        answer.unwrap(),
        json!({
            "auto_play_next": { "value": false, "device_override": true },
            "next_up_prompt_seconds": { "value": 120, "device_override": false },
            "intro_skip_mode": { "value": "never", "device_override": true },
            "auto_skip_credits": { "value": true, "device_override": false },
            "buffering_quality_mode": { "value": "ask", "device_override": false },
        })
    );
    assert_eq!(asked, [EVERY_PLAYBACK_KEY]);
}

#[test]
fn a_playback_value_of_another_kind_counts_as_the_default() {
    let server = TestServer::start(|_| {
        ok(json!({ "items": [
            null,
            { "key": 1 },
            { "key": "playback.auto_play_next", "value": 0, "scope": "profile_device" },
            { "key": "playback.next_up_prompt_seconds", "value": 12.5, "scope": 1 },
            { "key": "playback.intro_skip_mode", "value": "Always" },
            { "key": "playback.buffering_quality_mode", "value": ["never"] },
        ] }))
    });
    let (answer, _) = asked(&server, playback);
    assert_eq!(
        answer.unwrap(),
        json!({
            "auto_play_next": { "value": true, "device_override": true },
            "next_up_prompt_seconds": { "value": 30, "device_override": false },
            "intro_skip_mode": { "value": "ask", "device_override": false },
            "auto_skip_credits": { "value": false, "device_override": false },
            "buffering_quality_mode": { "value": "always", "device_override": false },
        })
    );
}

#[test]
fn a_server_without_the_buffering_mode_is_asked_again_for_the_others() {
    let server = TestServer::start(|request| match request.target.contains("buffering") {
        true => Reply::status(404),
        false => ok(json!({ "items": [{ "key": "playback.auto_play_next", "value": false }] })),
    });
    let (answer, asked) = asked(&server, playback);
    let answer = answer.unwrap();
    assert_eq!(answer["buffering_quality_mode"], Value::Null);
    assert_eq!(answer["auto_play_next"]["value"], json!(false));
    let (every_key, others) = (&asked[0], &asked[1]);
    assert_eq!(every_key, EVERY_PLAYBACK_KEY);
    assert_eq!(
        format!("{others}&keys=playback.buffering_quality_mode"),
        *every_key
    );
}

/// What Settings › Subtitles gets from these rows, the language's first.
fn subtitle_settings(rows: Value, revision: Value) -> Value {
    let server = TestServer::start(move |_| {
        ok(json!({ "items": rows.clone(), "revision": revision.clone() }))
    });
    let (answer, asked) = asked(&server, subtitles);
    assert_eq!(
        asked,
        [
            "GET /api/v2/settings/values/effective?keys=playback.subtitle_language&keys=playback.subtitle_mode\
             &keys=playback.show_forced_subtitles&keys=playback.subtitle_appearance"
        ]
    );
    answer.unwrap()
}

#[test]
fn the_subtitle_settings_come_as_the_picker_and_the_player_take_them() {
    let rows = json!([
        { "key": "playback.subtitle_language", "value": " pt-BR ", "suggested_values": ["en", " ", 1, "ja"] },
        { "key": "playback.subtitle_mode", "value": " ALWAYS" },
        { "key": "playback.show_forced_subtitles", "value": "false" },
        { "key": "playback.subtitle_appearance", "value": { "fontSize": "small" }, "scope": "profile_device" },
    ]);
    let answer = subtitle_settings(rows, json!(13));
    assert_eq!(answer["language"], "pt-BR");
    assert_eq!(answer["suggestions"], json!(["en", "ja"]));
    assert_eq!(answer["mode"], "always");
    assert_eq!(answer["show_forced"], false);
    assert_eq!(answer["text_opacity_supported"], false);
    let appearance = Appearance {
        font_size: "small".into(),
        ..Appearance::default()
    };
    assert_eq!(
        answer["appearance"],
        json!({ "value": appearance, "device_override": true })
    );
}

#[test]
fn subtitle_settings_nobody_set_are_the_defaults() {
    let answer = subtitle_settings(json!([]), json!(null));
    assert_eq!(
        answer,
        json!({
            "language": "",
            "suggestions": [],
            "mode": "auto",
            "show_forced": true,
            "appearance": { "value": Appearance::default(), "device_override": false },
            "text_opacity_supported": true,
        })
    );
}

#[test]
fn only_a_language_tag_is_a_language() {
    for (value, expected) in [
        ("en", "en"),
        ("en_US", "en_US"),
        ("eng-Latn-US\n", "eng-Latn-US"),
        ("und-US", "und-US"),
        ("Off", ""),
        ("UND", ""),
        ("Default", ""),
        ("e", ""),
        ("en--US", ""),
        ("\u{e9}n", ""),
        ("en-123456789", ""),
    ] {
        let rows = json!([{ "key": "playback.subtitle_language", "value": value }]);
        assert_eq!(
            subtitle_settings(rows, json!(30))["language"],
            expected,
            "{value}"
        );
    }
}

#[test]
fn a_failed_read_says_why() {
    for status in [404, 403] {
        let server = TestServer::start(move |_| Reply::status(status));
        let (answer, _) = asked(&server, playback);
        assert!(matches!(answer, Err(ApiError::Refused(refusal)) if refusal.status == status));
    }
    let server = TestServer::start(|_| Reply::ok(b"<html>".to_vec()));
    assert!(matches!(
        asked(&server, playback).0,
        Err(ApiError::Unreadable)
    ));
}

#[test]
fn a_value_is_stored_for_the_profile_or_for_this_device() {
    let server = TestServer::start(|_| ok(json!({ "revision": 4 })));
    let write_value = |key: &str, scope: &str, value: Value| {
        let arguments = arguments(json!({ "key": key, "scope": scope, "value": value }));
        write(api(&server, &Stop::default()), &arguments).unwrap();
    };
    write_value("playback.auto_play_next", "profile_device", json!(false));
    write_value("a/b c", "profile", json!({ "size": "é\"" }));
    let cleared = arguments(json!({ "key": "a/b c", "scope": "profile_device" }));
    let (_, asked) = asked(&server, |api| clear(api, &cleared));
    assert_eq!(
        asked,
        [
            r#"PUT /api/v2/settings/values/playback.auto_play_next?scope=profile_device {"value":false}"#,
            r#"PUT /api/v2/settings/values/a%2Fb%20c?scope=profile {"value":{"size":"é\""}}"#,
            "DELETE /api/v2/settings/values/a%2Fb%20c?scope=profile_device",
        ]
    );
}

#[test]
fn a_page_of_a_proxy_stored_nothing() {
    let arguments = arguments(json!({ "key": "k", "scope": "profile", "value": 1 }));
    for (body, stored) in [("", true), ("null", true), ("<html>", false)] {
        let server = TestServer::start(move |_| Reply::ok(body.into()));
        let written = write(api(&server, &Stop::default()), &arguments);
        assert_eq!(written.is_ok(), stored, "{body}");
    }
}
