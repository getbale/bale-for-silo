use serde_json::{Value as Json, json};

use super::*;
use crate::app_storage::{device, profile, server};

fn ask(stores: &Stores, name: &str, input: Json) -> Result<Json, String> {
    let answer = call(stores, name, input.to_string().as_bytes())?;
    Ok(serde_json::from_slice(&answer).unwrap())
}

/// As StoredSettings.cs asks for it.
#[test]
fn what_the_player_remembers_is_read_and_written_by_what_it_is() {
    let (stores, settings, _) = new_device();
    let names = [
        "buffering_mode",
        "title_art",
        "episode_images",
        "subtitles_match_device",
    ];
    for what in names {
        let of = json!({ "setting": "remembered", "what": what, "viewer": "v" });
        let read = || ask(&stores, "storage.read_setting", of.clone());
        assert_eq!(read(), Ok(json!(null)), "{what}");
        let mut write = of.clone();
        write["value"] = json!(what);
        let written = ask(&stores, "storage.write_setting", write);
        assert_eq!(written, Ok(json!(null)), "{what}");
        assert_eq!(read(), Ok(json!(what)));
    }
    assert_eq!(settings.all().unwrap().len(), names.len());
}

#[test]
fn what_rust_keeps_itself_is_only_read() {
    let (stores, settings, _) = new_device();
    for (setting, unset, value) in [
        ("hardware_decoding", json!("on"), json!("above_1080p")),
        ("sdr_white_nits", json!(100), json!(150)),
    ] {
        let of = json!({ "setting": setting });
        assert_eq!(ask(&stores, "storage.read_setting", of), Ok(unset));
        let write = json!({ "setting": setting, "value": value });
        assert!(ask(&stores, "storage.write_setting", write).is_err());
    }
    assert!(settings.all().unwrap().is_empty());
    let login = json!({ "setting": "playback_login", "account_scope": "a" });
    let made = ask(&stores, "storage.read_setting", login.clone()).unwrap();
    assert!(made.is_string());
    assert_eq!(ask(&stores, "storage.read_setting", login), Ok(made));
}

/// The debug server's list says what each one is by its name.
#[test]
fn every_setting_that_is_written_has_a_known_name() {
    let (stores, settings, _) = new_device();
    device::set_opens_last_profile(&stores, true).unwrap();
    device::set_remember_offer_answered(&stores, true).unwrap();
    device::set_sdr_white_nits(&stores, 150).unwrap();
    device::set_calendar_filter(&stores, Some("all")).unwrap();
    let server = "https://tv.example";
    server::keep_accent(&stores, server, Some("#102030")).unwrap();
    profile::keep_accent(&stores, "p", Some("#102030")).unwrap();
    profile::set_shows_audiobooks(&stores, server, "p", true).unwrap();
    let library = profile::LibraryBrowse::of("https://tv.example/", Some("p"), "l", None);
    library.keep_filter(&stores, "{}").unwrap();
    library.set_kept(&stores, false).unwrap();
    let remembered = profile::Remembered::TitleArt;
    remembered.keep(&stores, "v", "False").unwrap();
    let all = settings.all().unwrap();
    assert_eq!(all.len(), 10);
    let mut names = all.iter().map(|(name, _)| name);
    assert!(names.all(|name| names::of_setting(name).is_some()));
}

#[test]
fn a_failure_says_nothing_of_what_was_asked() {
    let (stores, _, _) = new_device();
    let of_secret =
        json!({ "setting": "remembered", "what": "title_art", "viewer": "secret", "value": 7 });
    let login = json!({ "setting": "playback_login", "account_scope": "secret", "value": 7 });
    let nothing = json!({ "setting": "secret" });
    for (stores, name, input) in [
        (&stores, "storage.write_setting", &of_secret),
        (&stores, "storage.write_setting", &login),
        (&stores, "storage.read_setting", &nothing),
        (&broken_device(), "storage.read_setting", &of_secret),
        (&broken_device(), "storage.journal_path", &nothing),
    ] {
        let failed = ask(stores, name, input.clone()).unwrap_err();
        assert!(!failed.contains("secret"), "{failed}");
    }
    let refused = ask(&broken_device(), "storage.read_setting", of_secret).unwrap_err();
    assert!(refused.ends_with("0x80004005"), "{refused}");
}

#[test]
fn the_session_before_the_list_is_read_as_it_was_written() {
    let (stores, settings, _) = new_device();
    let read = |stores: &Stores| legacy::session(stores).unwrap();
    assert!(read(&stores) == legacy::LegacySession::default());
    for (name, value) in [
        ("ServerUrl", "https://TV.example/"),
        ("ServerName.https://TV.example/", "Home"),
        ("ProfileId", "7"),
        ("ProfileName", "Somebody"),
        ("ProfileAvatar", "https://tv.example/a.png"),
        ("AccountName", "somebody"),
    ] {
        settings.put(name, text(value));
    }
    settings.put("AccessTokenExpiresAt", Value::Long(1_700_000_000));
    let session = read(&stores);
    assert_eq!(session.server_url.as_deref(), Some("https://TV.example/"));
    assert_eq!(session.server_name.as_deref(), Some("Home"));
    assert_eq!(session.profile_id.as_deref(), Some("7"));
    assert_eq!(session.profile_name.as_deref(), Some("Somebody"));
    assert_eq!(
        session.profile_avatar.as_deref(),
        Some("https://tv.example/a.png")
    );
    assert_eq!(session.account_name.as_deref(), Some("somebody"));
    assert_eq!(session.access_token_expires, Some(1_700_000_000));
}
