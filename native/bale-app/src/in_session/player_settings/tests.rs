use bale_core::app_storage::memory;
use bale_core::test_http::{Reply, Request};
use serde_json::json;

use super::*;
use crate::test_visit::home::{Home, json as answers};

const MODE: &str = "playback.buffering_quality_mode";

/// The server gives this mode, or doesn't know the setting.
fn home(mode: Option<&'static str>) -> Home {
    Home::signed_in(move |request: &Request| {
        if mode.is_none() && request.target.contains(MODE) {
            return Reply::status(422);
        }
        let row = |mode| json!({ "key": MODE, "value": mode, "scope": "profile" });
        let rows: Vec<_> = mode.map(row).into_iter().collect();
        answers(&json!({ "items": rows, "revision": 1 }))
    })
}

/// What a start goes by.
fn counts(session: &ApiSession, stores: &Stores) -> AskMode {
    let known = session.memory.settings.known();
    Keeper::of(session).buffering_mode(stores, &known.playback)
}

#[test]
fn a_start_before_the_first_read_goes_by_the_mode_of_the_last_time() {
    let stores = memory::open();
    let first = home(Some("ask"));
    let session = first.client();
    assert_eq!(counts(&session, &stores), AskMode::Always);
    ReadForPlayer::new(Arc::clone(&session))
        .read(&stores)
        .unwrap();
    assert_eq!(counts(&session, &stores), AskMode::Ask);

    // Bale starts anew: the server hasn't said it yet.
    session.memory.forget_viewer();
    assert!(!session.memory.settings.known().playback.was_read);
    assert_eq!(counts(&session, &stores), AskMode::Ask);
    // Another profile has its own.
    session
        .sign_in()
        .unwrap()
        .use_profile(Some("p2".into()), None);
    assert_eq!(counts(&session, &stores), AskMode::Always);
    session.sign_in().unwrap().use_profile(None, None);
    assert_eq!(counts(&session, &stores), AskMode::Always);
}

#[test]
fn a_server_without_the_mode_plays_as_it_is_by_default() {
    let stores = memory::open();
    let old = home(None);
    let session = old.client();
    let keeper = Keeper::of(&session);
    keeper
        .remember_buffering_mode(&stores, AskMode::Never)
        .unwrap();
    assert_eq!(counts(&session, &stores), AskMode::Never);
    ReadForPlayer::new(Arc::clone(&session))
        .read(&stores)
        .unwrap();
    assert_eq!(counts(&session, &stores), AskMode::Always);
    // It says nothing of what another version of the server would have.
    assert_eq!(
        keeper.remembered_buffering_mode(&stores),
        Some(AskMode::Never)
    );
}

#[test]
fn a_read_for_a_viewer_who_left_is_nobodys() {
    let stores = memory::open();
    let home = home(Some("never"));
    let session = home.client();
    let read = ReadForPlayer::new(Arc::clone(&session));
    session
        .sign_in()
        .unwrap()
        .use_profile(Some("p2".into()), None);
    assert!(matches!(read.read(&stores), Err(ApiError::Stopped)));
    assert!(stores.settings.all().unwrap().is_empty());
}

#[test]
fn what_cant_be_read_is_not_known() {
    let stores = memory::open();
    let home = home(Some("ask"));
    let session = home.client();
    let keeper = Keeper::of(&session);
    let key = keeper.settings_key().unwrap();
    for kept in ["", "Ask", "sometimes"] {
        Remembered::BufferingMode.keep(&stores, &key, kept).unwrap();
        assert_eq!(keeper.remembered_buffering_mode(&stores), None);
    }
}

#[test]
fn the_consoles_captions_are_a_profiles_choice() {
    let stores = memory::open();
    let home = home(None);
    let session = home.client();
    let keeper = Keeper::of(&session);
    assert!(!keeper.uses_xbox_captions(&stores));
    assert_eq!(keeper.keep_uses_xbox_captions(&stores, true), Ok(true));
    assert!(keeper.uses_xbox_captions(&stores));
    session
        .sign_in()
        .unwrap()
        .use_profile(Some("p2".into()), None);
    assert!(!Keeper::of(&session).uses_xbox_captions(&stores));
    assert_eq!(keeper.keep_uses_xbox_captions(&stores, false), Ok(true));
    assert!(!keeper.uses_xbox_captions(&stores));

    session.sign_in().unwrap().use_profile(None, None);
    let nobody = Keeper::of(&session);
    assert_eq!(nobody.keep_uses_xbox_captions(&stores, true), Ok(false));
    assert!(!nobody.uses_xbox_captions(&stores));
}
