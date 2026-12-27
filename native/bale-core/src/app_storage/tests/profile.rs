use super::*;
use crate::app_storage::profile::*;

#[test]
fn a_login_of_the_player_is_made_once_and_renewed_by_a_sign_in() {
    let (stores, settings, _) = new_device();
    let login = playback_login(&stores, "server.account").unwrap();
    // As C#'s Guid wrote it.
    assert_eq!((login.len(), login.matches('-').count()), (36, 4));
    assert!(settings.read("PlaybackLogin.server.account").unwrap() == Some(text(&login)));
    assert_eq!(playback_login(&stores, "server.account").unwrap(), login);
    assert_ne!(playback_login(&stores, "server.other").unwrap(), login);
    let renewed = renew_playback_login(&stores, "server.account").unwrap();
    assert_ne!(renewed, login);
    assert_eq!(playback_login(&stores, "server.account").unwrap(), renewed);
}

fn movies<'a>(account_scope: &'a str) -> LibraryTab<'a> {
    LibraryTab {
        account_scope,
        profile: Some("profile"),
        tab: "Movies",
    }
}

#[test]
fn a_tab_remembers_its_library() {
    let (stores, settings, _) = new_device();
    let tab = movies("server.account");
    assert_eq!(library_of_tab(&stores, tab, None), Ok(None));
    keep_library_of_tab(&stores, tab, "12").unwrap();
    let name = "ServerScope.server.account.profile.Movies";
    assert!(settings.read(name).unwrap() == Some(text("12")));
    assert_eq!(
        library_of_tab(&stores, tab, None).unwrap().as_deref(),
        Some("12")
    );
}

#[test]
fn only_the_account_of_the_first_session_inherits_its_libraries() {
    let (stores, settings, _) = new_device();
    settings.put("ServerUrl", text("https://TV.example/"));
    settings.put("Scope.profile.Movies", text("7"));
    let tab = movies("server");
    assert_eq!(library_of_tab(&stores, tab, None), Ok(None));
    // Another server that was saved later is taken over too, but had its own session.
    let other = Some("https://other.example");
    assert_eq!(library_of_tab(&stores, tab, other), Ok(None));
    let first = Some("https://TV.example/");
    assert_eq!(
        library_of_tab(&stores, tab, first).unwrap().as_deref(),
        Some("7")
    );
    assert!(settings.read("ServerScope.server.profile.Movies").unwrap() == Some(text("7")));
    // From then on it is the account's own.
    settings.put("Scope.profile.Movies", text("8"));
    assert_eq!(
        library_of_tab(&stores, tab, first).unwrap().as_deref(),
        Some("7")
    );
}

#[test]
fn an_accent_goes_when_the_server_decides_again() {
    let (stores, settings, _) = new_device();
    keep_accent(&stores, "account/profile", Some("#102030")).unwrap();
    assert!(settings.read("AccentOverride.account/profile").unwrap() == Some(text("#102030")));
    assert_eq!(
        accent(&stores, "account/profile").unwrap().as_deref(),
        Some("#102030")
    );
    keep_accent(&stores, "account/profile", None).unwrap();
    assert!(
        settings
            .read("AccentOverride.account/profile")
            .unwrap()
            .is_none()
    );
}

/// The hash was made with another SHA-256, of the text that C# hashed.
#[test]
fn audiobooks_are_off_until_a_yes_is_stored_for_this_server_and_profile() {
    let (stores, settings, _) = new_device();
    let server = "https://tv.example/silo";
    let shows = |server, profile| shows_audiobooks(&stores, server, profile);
    assert_eq!(shows(server, "account/profile"), Ok(false));
    set_shows_audiobooks(&stores, server, "account/profile", true).unwrap();
    let name =
        "nav.show_audiobooks.D774E3C5C4B8F3C858E33ECFDA5F1C507387811581E4F692521AEBAC5CF0A4A8";
    assert!(settings.read(name).unwrap() == Some(Value::YesNo(true)));
    assert_eq!(shows(server, "account/profile"), Ok(true));
    assert_eq!(shows(server, "profile"), Ok(false));
    assert_eq!(
        shows("https://other.example/silo", "account/profile"),
        Ok(false)
    );
    for other in [text("true"), Value::Whole(1), Value::YesNo(false)] {
        settings.put(name, other);
        assert_eq!(shows(server, "account/profile"), Ok(false));
    }
    assert!(shows_audiobooks(&broken_device(), server, "profile").is_err());
}

#[test]
fn a_librarys_filter_is_kept_unless_the_viewer_turned_it_off() {
    let (stores, settings, _) = new_device();
    let library = LibraryBrowse::of(
        "https://tv.example/",
        Some("profile"),
        "library",
        Some("movies"),
    );
    let name = "LibraryBrowse.045CE01706AE91E5ED05CBB5F6EAF78824271E13CC2C02293177E480004E6FCB";
    assert_eq!(library.is_kept(&stores), Ok(true));
    assert_eq!(library.filter(&stores), Ok(None));
    library.keep_filter(&stores, "{}").unwrap();
    assert!(settings.read(name).unwrap() == Some(text("{}")));
    assert_eq!(library.filter(&stores).unwrap().as_deref(), Some("{}"));
    library.set_kept(&stores, false).unwrap();
    let kept = settings.read(&format!("{name}.preserve")).unwrap();
    assert!(kept == Some(Value::YesNo(false)));
    assert_eq!(library.filter(&stores), Ok(None));
    library.forget_filter(&stores).unwrap();
    assert!(settings.read(name).unwrap().is_none());

    let of_nobody = LibraryBrowse::of("https://tv.example/", None, "library", None);
    of_nobody.keep_filter(&stores, "[]").unwrap();
    let name = "LibraryBrowse.096D005DBF46EB3763173C2FFE8B425D65B6CD23B74B4E5E12801899E4B32C56";
    assert!(settings.read(name).unwrap() == Some(text("[]")));
}

#[test]
fn what_is_remembered_of_a_viewers_settings_names_nobody() {
    let (stores, settings, _) = new_device();
    let viewer = "https://tv.example/\nprofile";
    for (what, name) in [
        (Remembered::BufferingMode, "buffering_mode."),
        (Remembered::TitleArt, "title_art."),
        (Remembered::EpisodeImages, "episode_images."),
        (Remembered::SubtitlesMatchDevice, "subtitles_match_device."),
    ] {
        assert_eq!(what.read(&stores, viewer), Ok(None));
        what.keep(&stores, viewer, "1").unwrap();
        let name = format!("{name}545ae6ae4e5ab26f2c6ab658");
        assert!(settings.read(&name).unwrap() == Some(text("1")), "{name}");
        assert_eq!(what.read(&stores, viewer).unwrap().as_deref(), Some("1"));
        assert_eq!(what.read(&stores, "https://tv.example/\nother"), Ok(None));
    }
}
