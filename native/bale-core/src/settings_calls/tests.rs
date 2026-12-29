use super::card_overlays::CardOverlayArguments;
use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::subtitle_appearance::Appearance;
use crate::test_http::{Reply, TestServer};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// The call's answer as its caller gets it, and what it asked.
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
    &keys=playback.audio_language&keys=playback.buffering_quality_mode&keys=playback.next_up_enabled";

#[test]
fn the_playback_settings_come_with_who_set_them() {
    let server = TestServer::start(|_| {
        ok(json!({ "items": [
            { "key": "playback.auto_play_next", "value": false, "scope": "profile_device" },
            { "key": "playback.next_up_prompt_seconds", "value": 300, "scope": "profile" },
            { "key": "playback.intro_skip_mode", "value": "never", "scope": "profile_device" },
            { "key": "playback.auto_skip_credits", "value": "True", "scope": "server" },
            { "key": "playback.buffering_quality_mode", "value": "ask" },
            { "key": "playback.next_up_enabled", "value": false, "scope": "profile_device" },
            { "key": "playback.auto_play_next", "value": true, "scope": "profile" },
            { "key": "playback.audio_language", "value": " pt-BR ", "scope": "profile_device", "suggested_values": ["en", " ", 1, "ja"] },
        ], "revision": 34 }))
    });
    let (answer, asked) = asked(&server, playback);
    assert_eq!(
        answer.unwrap(),
        json!({
            "auto_play_next": { "value": false, "device_override": true, "known": true },
            "next_up_prompt_seconds": { "value": 120, "device_override": false, "known": true },
            "intro_skip_mode": { "value": "never", "device_override": true, "known": true },
            "auto_skip_credits": { "value": true, "device_override": false, "known": true },
            "audio_language": { "value": "pt-BR", "device_override": true, "known": true },
            "audio_language_suggestions": ["en", "ja"],
            "offers_original_language": false,
            "buffering_quality_mode": { "value": "ask", "device_override": false, "known": true },
            "next_up_enabled": { "value": false, "device_override": true, "known": true },
            "was_read": true,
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
            "auto_play_next": { "value": true, "device_override": true, "known": true },
            "next_up_prompt_seconds": { "value": 30, "device_override": false, "known": true },
            "intro_skip_mode": { "value": "ask", "device_override": false, "known": true },
            "auto_skip_credits": { "value": false, "device_override": false, "known": true },
            "audio_language": { "value": "", "device_override": false, "known": true },
            "audio_language_suggestions": [],
            "offers_original_language": false,
            "buffering_quality_mode": { "value": "always", "device_override": false, "known": true },
            "next_up_enabled": { "value": true, "device_override": false, "known": true },
            "was_read": true,
        })
    );
}

#[test]
fn an_older_server_is_asked_again_without_what_it_does_not_know() {
    for (unknown, status, knows_buffering, requests) in [
        ("next_up_enabled", 422, true, 2),
        ("buffering", 422, false, 3),
        ("buffering", 404, false, 3),
    ] {
        let server = TestServer::start(move |request| match request.target.contains(unknown) {
            true => Reply::status(status),
            false => ok(json!({ "items": [{ "key": "playback.auto_play_next", "value": false }] })),
        });
        let (answer, asked) = asked(&server, playback);
        let answer = answer.unwrap();
        let default =
            |value, known| json!({ "value": value, "device_override": false, "known": known });
        assert_eq!(answer["next_up_enabled"], default(json!(true), false));
        assert_eq!(
            answer["buffering_quality_mode"],
            default(json!("always"), knows_buffering)
        );
        assert_eq!(answer["auto_play_next"]["value"], json!(false));
        let mut every_key = EVERY_PLAYBACK_KEY;
        for asked in &asked {
            assert_eq!(asked, every_key);
            every_key = every_key.rsplit_once('&').unwrap().0;
        }
        assert_eq!(asked.len(), requests);
    }
}

#[test]
fn a_server_that_knows_none_of_the_playback_settings_is_not_asked_forever() {
    let server = TestServer::start(|_| Reply::status(422));
    let (answer, asked) = asked(&server, playback);
    assert!(answer.is_err());
    assert_eq!(asked.len(), 3);
}

#[test]
fn the_original_language_is_no_language_however_it_is_stored() {
    for value in [
        json!(null),
        json!("x-silo-original"),
        json!("original"),
        json!("OriginalLanguage"),
    ] {
        let row =
            json!({ "key": "playback.audio_language", "value": value, "scope": "profile_device" });
        let server =
            TestServer::start(move |_| ok(json!({ "items": [row.clone()], "revision": 35 })));
        let (answer, _) = asked(&server, playback);
        let answer = answer.unwrap();
        assert_eq!(
            answer["audio_language"],
            json!({ "value": "", "device_override": true, "known": true })
        );
        assert_eq!(answer["offers_original_language"], json!(true));
    }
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
    assert_eq!(answer["language"]["value"], "pt-BR");
    assert_eq!(answer["suggestions"], json!(["en", "ja"]));
    assert_eq!(answer["mode"]["value"], "always");
    assert_eq!(answer["show_forced"]["value"], false);
    assert_eq!(answer["text_opacity_supported"], false);
    let appearance = Appearance {
        font_size: "small".into(),
        ..Appearance::default()
    };
    assert_eq!(
        answer["appearance"],
        json!({ "value": appearance, "device_override": true, "known": true })
    );
}

#[test]
fn subtitle_settings_nobody_set_are_the_defaults() {
    let answer = subtitle_settings(json!([]), json!(null));
    assert_eq!(
        answer,
        json!({
            "language": { "value": "", "device_override": false, "known": true },
            "suggestions": [],
            "mode": { "value": "auto", "device_override": false, "known": true },
            "show_forced": { "value": true, "device_override": false, "known": true },
            "appearance": { "value": Appearance::default(), "device_override": false, "known": true },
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
            subtitle_settings(rows, json!(30))["language"]["value"],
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
    let write_value = |key: &str, scope: Scope, value: Value| {
        write(api(&server, &Stop::default()), key, scope, &value).unwrap();
    };
    write_value("playback.auto_play_next", Scope::Device, json!(false));
    write_value("a/b c", Scope::Profile, json!({ "size": "é\"" }));
    let (_, asked) = asked(&server, |api| clear(api, "a/b c", Scope::Device));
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
fn removing_a_value_that_is_not_there_is_no_failure() {
    for (status, removed) in [(204, true), (404, true), (403, false), (422, false)] {
        let server = TestServer::start(move |_| Reply::status(status));
        let answer = clear(api(&server, &Stop::default()), "k", Scope::Device);
        assert_eq!(answer.is_ok(), removed, "{status}");
    }
}

#[test]
fn a_page_of_a_proxy_stored_nothing() {
    for (body, stored) in [("", true), ("null", true), ("<html>", false)] {
        let server = TestServer::start(move |_| Reply::ok(body.into()));
        let written = write(
            api(&server, &Stop::default()),
            "k",
            Scope::Profile,
            &json!(1),
        );
        assert_eq!(written.is_ok(), stored, "{body}");
    }
}

const OVERLAY_CONFIG: &str = "/api/v2/settings/overlay-config";
const CHOSEN_OVERLAYS: &str =
    "GET /api/v2/settings/values/effective?keys=ui.card_overlays&keys=ui.card_overlays_enabled";

/// The badges as the caller gets them, and what was asked for them, sorted: both are asked for at
/// once.
fn badges(
    has_profile: bool,
    config: impl Fn() -> Reply + Send + Sync + 'static,
    chosen: impl Fn() -> Reply + Send + Sync + 'static,
) -> (Result<Value, ApiError>, Vec<String>) {
    let server = TestServer::start(move |request| match request.path() == OVERLAY_CONFIG {
        true => config(),
        false => chosen(),
    });
    let given: CardOverlayArguments = arguments(json!({ "has_profile": has_profile }));
    let (answer, mut asked) = asked(&server, |api| card_overlays(api, &given));
    asked.sort_unstable();
    (answer, asked)
}

fn overlay_config() -> Reply {
    ok(json!({ "enabled": true, "defaults": { "version": 2, "preset": "pill" } }))
}

fn chosen_overlays() -> Reply {
    let document = json!({ "version": 2, "preset": "band" });
    ok(json!({ "items": [{ "key": "ui.card_overlays", "value": document }] }))
}

#[test]
fn the_profiles_badges_count_before_the_servers() {
    let (answer, asked) = badges(true, overlay_config, chosen_overlays);
    assert_eq!(answer.unwrap()["preset"], "band");
    assert_eq!(
        asked,
        [&format!("GET {OVERLAY_CONFIG}")[..], CHOSEN_OVERLAYS]
    );
}

#[test]
fn without_a_profile_only_the_servers_badges_are_asked_for() {
    let (answer, asked) = badges(false, overlay_config, chosen_overlays);
    assert_eq!(answer.unwrap()["preset"], "pill");
    assert_eq!(asked, [format!("GET {OVERLAY_CONFIG}")]);
}

#[test]
fn a_server_that_knows_no_badges_has_chosen_none() {
    for status in [404, 501] {
        let (answer, _) = badges(true, overlay_config, move || Reply::status(status));
        assert_eq!(answer.unwrap()["preset"], "pill");
        let (answer, _) = badges(true, move || Reply::status(status), chosen_overlays);
        assert_eq!(answer.unwrap()["preset"], "band");
    }
}

#[test]
fn any_other_failure_is_the_calls_and_the_servers_document_comes_first() {
    let refused = |answer: Result<Value, ApiError>| match answer {
        Err(ApiError::Refused(refusal)) => refusal.status,
        _ => 0,
    };
    let (answer, _) = badges(true, overlay_config, || Reply::status(403));
    assert_eq!(refused(answer), 403);
    let (answer, _) = badges(true, || Reply::status(500), || Reply::status(403));
    assert_eq!(refused(answer), 500);
    let (answer, _) = badges(true, || Reply::ok(b"<html>".to_vec()), chosen_overlays);
    assert!(matches!(answer, Err(ApiError::Unreadable)));
}
