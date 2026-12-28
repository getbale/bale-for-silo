use super::*;
use crate::app_storage::{device, profile, server};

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
