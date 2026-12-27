use serde_json::{Value as Json, json};

use super::*;

fn ask(stores: &Stores, name: &str, input: Json) -> Result<Json, String> {
    let answer = call(stores, name, input.to_string().as_bytes())?;
    Ok(serde_json::from_slice(&answer).unwrap())
}

/// Each setting as StoredSettings.cs asks for it: what is read before anything is stored, and a value that is kept.
#[test]
fn every_setting_can_be_read_and_written_by_what_it_is() {
    let (stores, settings, _) = new_device();
    let library = json!({ "server": "https://tv.example/", "profile_scope": "p", "library": "l", "media_type": null });
    let of = |name: &str, whose: Json| {
        let mut setting = whose;
        setting["setting"] = json!(name);
        setting
    };
    let server = json!({ "server": "https://tv.example" });
    let tab = json!({ "account_scope": "a", "profile": "p", "tab": "Movies" });
    for (setting, unset, value) in [
        (
            of("opens_last_profile", json!({})),
            json!(false),
            json!(true),
        ),
        (
            of("remember_offer_answered", json!({})),
            json!(false),
            json!(true),
        ),
        (of("sdr_white_nits", json!({})), json!(100), json!(150)),
        (
            of("hardware_decoding", json!({})),
            json!("on"),
            json!("above_1080p"),
        ),
        (of("calendar_filter", json!({})), json!(null), json!("all")),
        (
            of("server_name", server.clone()),
            json!(null),
            json!("Home"),
        ),
        (
            of("server_mark", server.clone()),
            json!(null),
            json!("https://tv.example/m"),
        ),
        (of("server_accent", server), json!(null), json!("#102030")),
        (of("library_of_tab", tab), json!(null), json!("7")),
        (
            of("profile_accent", json!({ "profile_scope": "p" })),
            json!(null),
            json!("#102030"),
        ),
        (
            of(
                "audiobooks",
                json!({ "server": "https://tv.example", "profile_scope": "p" }),
            ),
            json!(false),
            json!(true),
        ),
        (
            of("library_filter", library.clone()),
            json!(null),
            json!("{}"),
        ),
        (
            of("library_filter_kept", library),
            json!(true),
            json!(false),
        ),
        (
            of("remembered", json!({ "what": "title_art", "viewer": "v" })),
            json!(null),
            json!("False"),
        ),
    ] {
        assert_eq!(
            ask(&stores, "storage.read_setting", setting.clone()),
            Ok(unset),
            "{setting}"
        );
        let mut write = setting.clone();
        write["value"] = value.clone();
        assert_eq!(
            ask(&stores, "storage.write_setting", write),
            Ok(json!(null)),
            "{setting}"
        );
        assert_eq!(
            ask(&stores, "storage.read_setting", setting.clone()),
            Ok(value),
            "{setting}"
        );
    }
    let all = settings.all().unwrap();
    assert_eq!(all.len(), 14);
    assert!(
        all.iter()
            .all(|(name, _)| names::of_setting(name).is_some())
    );
}

#[test]
fn a_failure_says_nothing_of_what_was_asked() {
    let (stores, _, _) = new_device();
    let of_secret = json!({ "setting": "server_name", "server": "secret", "value": 7 });
    let accent = json!({ "setting": "profile_accent", "profile_scope": "secret", "value": 7 });
    let nothing = json!({ "setting": "secret" });
    for (stores, name, input) in [
        (&stores, "storage.write_setting", &of_secret),
        (&stores, "storage.write_setting", &accent),
        (&stores, "storage.read_setting", &nothing),
        (&broken_device(), "storage.read_setting", &of_secret),
        (&stores, "storage.path", &json!("journal")),
        (
            &stores,
            "storage.keep_secret",
            &json!({ "secret": "secret", "key": "secret" }),
        ),
    ] {
        let failed = ask(stores, name, input.clone()).unwrap_err();
        assert!(
            !failed.replace("storage.keep_secret", "").contains("secret"),
            "{failed}"
        );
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
