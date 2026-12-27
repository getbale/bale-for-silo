use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::api;
use crate::test_http::{Reply, Request, TestServer};

const PROFILES: &str = "/api/v2/profiles";

fn answer(request: &Request) -> Reply {
    json_reply(match request.path() {
        PROFILES => json!({ "items": [
            { "id": "other", "name": "Other", "language": "de" },
            {
                "id": "own", "name": "Own", "language": " ja ",
                "subtitle_language": "fr", "subtitle_mode": "always",
            },
        ] }),
        _ => json!({ "items": [
            { "key": "playback.subtitle_language", "value": "es" },
            { "key": "playback.subtitle_mode", "value": "always" },
            { "key": "playback.show_forced_subtitles", "value": false },
        ] }),
    })
}

fn json_reply(body: Value) -> Reply {
    Reply::Full {
        status: 200,
        headers: vec![("Content-Type".into(), "application/json".into())],
        body: body.to_string().into_bytes(),
    }
}

fn read(server: &TestServer, language: Option<&str>) -> Result<AutoSettings, ApiError> {
    let headers = [("X-Profile-Id".to_owned(), "own".to_owned())];
    let stop = Stop::default();
    let api = Api {
        headers: &headers,
        ..api(server, &stop)
    };
    AutoSettings::read(api, language)
}

fn subtitles(language: Option<&str>, mode: &str, show_forced: bool) -> Option<AutoContext> {
    Some(AutoContext {
        preferred_language: language.map(str::to_owned),
        mode: Some(mode.to_owned()),
        show_forced,
        ..AutoContext::default()
    })
}

fn settings(language: Option<&str>, subtitles: Option<AutoContext>) -> AutoSettings {
    AutoSettings {
        audio_language: language.map(str::to_owned),
        subtitles,
    }
}

#[test]
fn the_servers_resolved_settings_count_before_the_profiles_own() {
    let server = TestServer::start(answer);
    let resolved = subtitles(Some("es"), "always", false);
    let known = read(&server, Some(" pt ")).unwrap();
    assert_eq!(known, settings(Some("pt"), resolved.clone()));
    // A setting that was read and holds no preference is one too.
    let none = read(&server, Some("")).unwrap();
    assert_eq!(none, settings(None, resolved.clone()));
    let unknown = read(&server, None).unwrap();
    assert_eq!(unknown, settings(Some("ja"), resolved));
}

#[test]
fn no_subtitle_language_is_none_and_not_an_empty_one() {
    let server = TestServer::start(|request| match request.path() {
        PROFILES => answer(request),
        _ => json_reply(json!({ "items": [] })),
    });
    let read = read(&server, Some("en")).unwrap();
    assert_eq!(read.subtitles, subtitles(None, "auto", true));
}

#[test]
fn without_the_settings_the_profiles_own_fields_count() {
    let server = TestServer::start(|request| match request.path() {
        PROFILES => answer(request),
        _ => Reply::status(400),
    });
    let own = subtitles(Some("fr"), "always", true);
    assert_eq!(read(&server, None).unwrap(), settings(Some("ja"), own));
}

#[test]
fn without_the_profile_the_settings_still_count() {
    let server = TestServer::start(|request| match request.path() {
        PROFILES => Reply::status(400),
        _ => answer(request),
    });
    let resolved = subtitles(Some("es"), "always", false);
    assert_eq!(read(&server, None).unwrap(), settings(None, resolved));

    let nothing = TestServer::start(|_| Reply::status(400));
    let unread = read(&nothing, Some("en")).unwrap();
    assert_eq!(unread, settings(Some("en"), None));
}

#[test]
fn a_rejected_login_ends_the_read() {
    let server = TestServer::start(|_| Reply::status(401));
    assert!(read(&server, None).unwrap_err().is_login_rejected());
}

#[test]
fn nothing_is_asked_without_a_profile() {
    let server = TestServer::start(|request| -> Reply { panic!("asked for {}", request.path()) });
    let read = AutoSettings::read(api(&server, &Stop::default()), Some("en"));
    assert_eq!(read.unwrap(), AutoSettings::default());
}

#[test]
fn a_console_that_decodes_nothing_adds_nothing_to_the_settings() {
    let console: Value = json!({ "decode_codecs": [], "passthrough": null });
    let audio: AudioCapabilities = serde_json::from_value(console).unwrap();
    let auto = AutoSettings::unread(Some(" en ")).on(audio.clone());
    assert_eq!(auto.audio_language.as_deref(), Some("en"));
    assert_eq!(auto.subtitles, None);
    assert_eq!(auto.audio, audio);
}
