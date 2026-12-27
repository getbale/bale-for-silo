mod recorded;

use serde_json::{Value, json};

use super::*;
use crate::api::Stop;
use crate::landing_calls::tests::{api, ok};
use crate::settings_calls::{AskMode, Setting, SubtitleMode};
use crate::subtitle_appearance::Appearance;
use crate::test_http::{Reply, Request, TestServer};

/// Answers a read with `rows` and takes every change.
fn server_with(rows: Value) -> TestServer {
    TestServer::start(move |request| match request.method.as_str() {
        "GET" => ok(json!({ "items": rows.clone(), "revision": 35 })),
        _ => Reply::status(204),
    })
}

fn row(key: &str, value: Value, scope: &str) -> Value {
    json!({ "key": format!("playback.{key}"), "value": value, "scope": scope })
}

/// The changes the server got, without the common start of their addresses.
fn stored(server: &TestServer) -> Vec<String> {
    server.requests().iter().filter_map(change_of).collect()
}

fn change_of(request: &Request) -> Option<String> {
    let start = "/api/v2/settings/values/playback.";
    let (key, scope) = request.target.strip_prefix(start)?.split_once("?scope=")?;
    let body = String::from_utf8_lossy(&request.body);
    let text = format!("{} {key} {scope} {body}", request.method);
    Some(text.trim_end().to_owned())
}

fn reads(server: &TestServer) -> usize {
    let requests = server.requests();
    requests.iter().filter(|it| it.method == "GET").count()
}

fn change(settings: &ViewerSettings, server: &TestServer, change: Change) -> Result<(), ApiError> {
    settings.change(api(server, &Stop::default()), 0, &change)
}

fn read_playback(settings: &ViewerSettings, server: &TestServer) {
    let stop = Stop::default();
    settings.read_playback(api(server, &stop), 0).unwrap();
}

fn read_subtitles(settings: &ViewerSettings, server: &TestServer) {
    let stop = Stop::default();
    settings.read_subtitles(api(server, &stop), 0).unwrap();
}

fn of_profile<T>(value: T) -> Setting<T> {
    Setting {
        device_override: false,
        ..Setting::of_this_device(value)
    }
}

#[test]
fn before_a_read_the_defaults_count() {
    let known = ViewerSettings::default().known();
    let PlaybackSettings {
        auto_play_next,
        next_up_prompt_seconds,
        intro_skip_mode,
        auto_skip_credits,
        audio_language,
        buffering_quality_mode,
        next_up_enabled,
        was_read,
        ..
    } = known.playback;
    assert_eq!(auto_play_next, Setting::unknown(true));
    assert_eq!(next_up_prompt_seconds, Setting::unknown(30));
    assert_eq!(intro_skip_mode, Setting::unknown(AskMode::Ask));
    assert_eq!(auto_skip_credits, Setting::unknown(false));
    assert_eq!(audio_language, Setting::unknown(String::new()));
    assert_eq!(buffering_quality_mode, Setting::unknown(AskMode::Always));
    assert_eq!(next_up_enabled, Setting::unknown(true));
    assert!(!was_read);
    let subtitles = known.subtitles;
    assert_eq!(subtitles.language, Setting::unknown(String::new()));
    assert_eq!(subtitles.mode, Setting::unknown(SubtitleMode::Auto));
    assert_eq!(subtitles.show_forced, Setting::unknown(true));
    assert_eq!(
        subtitles.appearance,
        Setting::unknown(Appearance::default())
    );
    assert!(subtitles.text_opacity_supported);
}

#[test]
fn a_failed_read_keeps_what_is_known() {
    let settings = ViewerSettings::default();
    read_playback(
        &settings,
        &server_with(json!([row("auto_play_next", json!(false), "profile")])),
    );
    read_subtitles(
        &settings,
        &server_with(json!([row("subtitle_mode", json!("always"), "profile")])),
    );
    let before = settings.known();
    let down = TestServer::start(|_| Reply::status(500));
    let stop = Stop::default();
    assert!(settings.read_playback(api(&down, &stop), 0).is_err());
    assert!(settings.read_subtitles(api(&down, &stop), 0).is_err());
    assert_eq!(settings.known(), before);
    assert!(!before.playback.auto_play_next.value);
    assert_eq!(before.subtitles.mode.value, SubtitleMode::Always);
}

#[test]
fn only_other_values_make_another_version() {
    let settings = ViewerSettings::default();
    let (first, _) = settings.changed_since(0).unwrap();
    assert!(settings.changed_since(first).is_none());
    let server = server_with(json!([row("auto_play_next", json!(false), "profile")]));
    read_playback(&settings, &server);
    let (second, known) = settings.changed_since(first).unwrap();
    assert!(!known.playback.auto_play_next.value);
    read_playback(&settings, &server);
    assert!(settings.changed_since(second).is_none());
    settings.forget();
    let (_, known) = settings.changed_since(second).unwrap();
    assert_eq!(known.viewer, 1);
    assert_eq!(known.playback, PlaybackSettings::default());
}

#[test]
fn a_read_for_a_viewer_who_left_counts_for_nothing() {
    let settings = ViewerSettings::default();
    let inner = settings.clone();
    let server = TestServer::start(move |_| {
        inner.forget();
        ok(json!({ "items": [row("auto_play_next", json!(false), "profile")] }))
    });
    let stop = Stop::default();
    settings.read_playback(api(&server, &stop), 0).unwrap();
    settings.read_subtitles(api(&server, &stop), 1).unwrap();
    assert_eq!(server.requests().len(), 2);
    let read = settings.read_playback(api(&server, &stop), 1);
    assert!(matches!(read, Err(ApiError::Stopped)));
    assert_eq!(server.requests().len(), 2);
    let known = settings.known();
    assert_eq!(known.playback, PlaybackSettings::default());
    assert_eq!(known.subtitles, SubtitleSettings::default());
}

#[test]
fn a_change_of_a_viewer_who_left_is_not_sent() {
    let settings = ViewerSettings::default();
    settings.forget();
    let server = server_with(json!([]));
    let answer = change(&settings, &server, Change::AutoSkipCredits(Some(true)));
    assert!(matches!(answer, Err(ApiError::Stopped)));
    assert!(server.requests().is_empty());
}

#[test]
fn a_read_that_began_before_a_change_does_not_bring_the_old_value_back() {
    let settings = ViewerSettings::default();
    let inner = settings.clone();
    let writes = server_with(json!([]));
    let server = TestServer::start(move |_| {
        change(&inner, &writes, Change::AutoSkipCredits(Some(true))).unwrap();
        ok(json!({ "items": [
            row("auto_skip_credits", json!(false), "profile"),
            row("intro_skip_mode", json!("never"), "profile"),
        ] }))
    });
    read_playback(&settings, &server);
    let playback = settings.known().playback;
    assert_eq!(playback.auto_skip_credits, Setting::of_this_device(true));
    // What nobody changed meanwhile is news.
    assert_eq!(playback.intro_skip_mode, of_profile(AskMode::Never));
    // The next read counts again.
    read_playback(
        &settings,
        &server_with(json!([row("auto_skip_credits", json!(false), "profile")])),
    );
    let credits = settings.known().playback.auto_skip_credits;
    assert_eq!(credits, of_profile(false));
}

#[test]
fn a_stopped_read_counts_for_nothing() {
    let settings = ViewerSettings::default();
    let stop = Stop::default();
    let server = server_with(json!([row("auto_play_next", json!(false), "profile")]));
    stop.stop();
    assert!(settings.read_playback(api(&server, &stop), 0).is_err());
    assert_eq!(settings.known().playback, PlaybackSettings::default());
}

#[test]
fn a_playback_setting_is_stored_for_this_device_and_not_read_again() {
    let settings = ViewerSettings::default();
    let server = server_with(json!([]));
    for (given, sent) in [
        (
            Change::NextUpPromptSeconds(Some(600)),
            r#"PUT next_up_prompt_seconds profile_device {"value":120}"#,
        ),
        (
            Change::IntroSkipMode(Some(AskMode::Never)),
            r#"PUT intro_skip_mode profile_device {"value":"never"}"#,
        ),
        (
            Change::AutoSkipCredits(Some(true)),
            r#"PUT auto_skip_credits profile_device {"value":true}"#,
        ),
        (
            Change::AudioLanguage(Some("ja".into())),
            r#"PUT audio_language profile_device {"value":"ja"}"#,
        ),
        (
            Change::BufferingQualityMode(Some(AskMode::Ask)),
            r#"PUT buffering_quality_mode profile_device {"value":"ask"}"#,
        ),
    ] {
        change(&settings, &server, given).unwrap();
        assert_eq!(stored(&server).last().unwrap(), sent);
    }
    assert_eq!(reads(&server), 0);
    let playback = settings.known().playback;
    assert_eq!(
        playback.next_up_prompt_seconds,
        Setting::of_this_device(120)
    );
    assert_eq!(
        playback.intro_skip_mode,
        Setting::of_this_device(AskMode::Never)
    );
    assert_eq!(playback.auto_skip_credits, Setting::of_this_device(true));
    assert_eq!(
        playback.audio_language,
        Setting::of_this_device("ja".to_owned())
    );
    let buffering = playback.buffering_quality_mode;
    assert_eq!(buffering, Setting::of_this_device(AskMode::Ask));
}

#[test]
fn the_original_language_is_stored_by_its_name_and_known_as_no_language() {
    let settings = ViewerSettings::default();
    let server = server_with(json!([]));
    let original = Change::AudioLanguage(Some("x-silo-original".into()));
    change(&settings, &server, original).unwrap();
    assert_eq!(
        stored(&server),
        [r#"PUT audio_language profile_device {"value":"x-silo-original"}"#]
    );
    let language = settings.known().playback.audio_language;
    assert_eq!(language, Setting::of_this_device(String::new()));
}

#[test]
fn the_profiles_setting_counts_again_after_this_devices_value_is_removed() {
    for (given, key) in [
        (Change::NextUpPromptSeconds(None), "next_up_prompt_seconds"),
        (Change::IntroSkipMode(None), "intro_skip_mode"),
        (Change::AutoSkipCredits(None), "auto_skip_credits"),
        (Change::AudioLanguage(None), "audio_language"),
        (Change::BufferingQualityMode(None), "buffering_quality_mode"),
    ] {
        let settings = ViewerSettings::default();
        let server = server_with(json!([
            row("next_up_prompt_seconds", json!(10), "profile"),
            row("intro_skip_mode", json!("always"), "profile"),
            row("auto_skip_credits", json!(true), "profile"),
            row("audio_language", json!("ko"), "profile"),
            row("buffering_quality_mode", json!("never"), "profile"),
        ]));
        change(&settings, &server, given).unwrap();
        assert_eq!(stored(&server), [format!("DELETE {key} profile_device")]);
        assert_eq!(reads(&server), 1);
        let playback = settings.known().playback;
        assert_eq!(playback.next_up_prompt_seconds, of_profile(10));
        assert_eq!(playback.intro_skip_mode, of_profile(AskMode::Always));
        assert_eq!(playback.auto_skip_credits, of_profile(true));
        assert_eq!(playback.audio_language, of_profile("ko".to_owned()));
        assert_eq!(playback.buffering_quality_mode, of_profile(AskMode::Never));
    }
}

#[test]
fn a_failed_read_after_use_profile_setting_is_the_changes_failure() {
    let settings = ViewerSettings::default();
    let server = TestServer::start(|request| match request.method.as_str() {
        "GET" => Reply::status(500),
        _ => Reply::status(204),
    });
    assert!(change(&settings, &server, Change::IntroSkipMode(None)).is_err());
}

fn next_episode_rows(enabled: bool, auto_play: bool) -> Value {
    json!([
        row("next_up_enabled", json!(enabled), "profile"),
        row("auto_play_next", json!(auto_play), "profile"),
    ])
}

#[test]
fn a_next_episode_choice_stores_the_key_that_decides_last_or_first_for_off() {
    for (mode, sent) in [
        (
            NextEpisodeMode::Off,
            [
                r#"PUT next_up_enabled profile_device {"value":false}"#,
                r#"PUT auto_play_next profile_device {"value":false}"#,
            ],
        ),
        (
            NextEpisodeMode::Ask,
            [
                r#"PUT auto_play_next profile_device {"value":false}"#,
                r#"PUT next_up_enabled profile_device {"value":true}"#,
            ],
        ),
        (
            NextEpisodeMode::AutoPlay,
            [
                r#"PUT auto_play_next profile_device {"value":true}"#,
                r#"PUT next_up_enabled profile_device {"value":true}"#,
            ],
        ),
    ] {
        let settings = ViewerSettings::default();
        let server = server_with(next_episode_rows(true, true));
        read_playback(&settings, &server);
        change(&settings, &server, Change::NextEpisode(Some(mode))).unwrap();
        assert_eq!(stored(&server), sent);
        let playback = settings.known().playback;
        let (enabled, auto_play) = (playback.next_up_enabled, playback.auto_play_next);
        assert_eq!(
            enabled,
            Setting::of_this_device(mode != NextEpisodeMode::Off)
        );
        assert_eq!(
            auto_play,
            Setting::of_this_device(mode == NextEpisodeMode::AutoPlay)
        );
    }
}

#[test]
fn a_server_without_off_gets_only_the_auto_play_choice() {
    let settings = ViewerSettings::default();
    let server = TestServer::start(|request| match request.target.contains("next_up_enabled") {
        true => Reply::status(422),
        false => ok(json!({ "items": [], "revision": 30 })),
    });
    read_playback(&settings, &server);
    let choose = |mode| change(&settings, &server, Change::NextEpisode(mode)).unwrap();
    choose(Some(NextEpisodeMode::Off));
    assert!(stored(&server).is_empty());
    choose(Some(NextEpisodeMode::Ask));
    choose(None);
    assert_eq!(
        stored(&server),
        [
            r#"PUT auto_play_next profile_device {"value":false}"#,
            "DELETE auto_play_next profile_device"
        ]
    );
}

#[test]
fn a_failed_next_episode_choice_leaves_off_as_it_was() {
    let settings = ViewerSettings::default();
    let server = TestServer::start(|request| {
        match request.method == "PUT" && request.target.contains("next_up_enabled") {
            true => Reply::status(500),
            false if request.method == "GET" => {
                ok(json!({ "items": next_episode_rows(false, false) }))
            }
            false => Reply::status(204),
        }
    });
    read_playback(&settings, &server);
    let auto_play = Change::NextEpisode(Some(NextEpisodeMode::AutoPlay));
    assert!(change(&settings, &server, auto_play).is_err());
    let playback = settings.known().playback;
    assert!(!playback.next_up_enabled.value);
    assert_eq!(playback.auto_play_next, Setting::of_this_device(true));
}

#[test]
fn the_profiles_next_episode_drops_both_of_this_devices_values() {
    let settings = ViewerSettings::default();
    let server = TestServer::start(|request| match request.method.as_str() {
        "GET" => ok(json!({ "items": next_episode_rows(true, false) })),
        // The server has no value of this device for one of them.
        _ if request.target.contains("auto_play") => Reply::status(404),
        _ => Reply::status(204),
    });
    read_playback(&settings, &server);
    change(&settings, &server, Change::NextEpisode(None)).unwrap();
    assert_eq!(
        stored(&server),
        [
            "DELETE next_up_enabled profile_device",
            "DELETE auto_play_next profile_device"
        ]
    );
    assert_eq!(reads(&server), 2);
}

#[test]
fn a_subtitle_choice_is_the_profiles_and_read_again() {
    let settings = ViewerSettings::default();
    // A value of this device outranks the profile's: the page shows what the server resolves.
    let server = server_with(json!([row(
        "subtitle_mode",
        json!("always"),
        "profile_device"
    )]));
    let choose = |given| change(&settings, &server, given).unwrap();
    choose(Change::SubtitleLanguage(" fr ".into()));
    choose(Change::SubtitleLanguage(String::new()));
    choose(Change::SubtitleMode(SubtitleMode::Off));
    choose(Change::ShowForcedSubtitles(false));
    assert_eq!(
        stored(&server),
        [
            r#"PUT subtitle_language profile {"value":"fr"}"#,
            "DELETE subtitle_language profile",
            r#"PUT subtitle_mode profile {"value":"off"}"#,
            r#"PUT show_forced_subtitles profile {"value":false}"#,
        ]
    );
    assert_eq!(reads(&server), 4);
    let mode = settings.known().subtitles.mode;
    assert_eq!(mode, Setting::of_this_device(SubtitleMode::Always));
}

#[test]
fn a_stored_subtitle_choice_stays_when_only_the_read_after_it_fails() {
    let settings = ViewerSettings::default();
    let server = TestServer::start(|request| match request.method.as_str() {
        "GET" => Reply::status(500),
        _ => Reply::status(204),
    });
    let choose = |given| change(&settings, &server, given).unwrap();
    choose(Change::SubtitleLanguage("fr".into()));
    choose(Change::SubtitleMode(SubtitleMode::Off));
    choose(Change::ShowForcedSubtitles(false));
    let subtitles = settings.known().subtitles;
    assert_eq!(subtitles.language, of_profile("fr".to_owned()));
    assert_eq!(subtitles.mode, of_profile(SubtitleMode::Off));
    assert_eq!(subtitles.show_forced, of_profile(false));
}

#[test]
fn a_refused_change_shows_nothing() {
    let settings = ViewerSettings::default();
    let server = TestServer::start(|_| Reply::status(400));
    for given in [
        Change::SubtitleLanguage("fr".into()),
        Change::SubtitleAppearance(Appearance::default()),
        Change::AppearanceOfThisDevice(true),
        Change::IntroSkipMode(Some(AskMode::Never)),
        Change::BufferingQualityMode(None),
    ] {
        assert!(change(&settings, &server, given).is_err());
    }
    assert_eq!(settings.known(), KnownSettings::default());
}

fn sized(size: &str) -> Appearance {
    Appearance {
        font_size: size.into(),
        ..Appearance::default()
    }
}

#[test]
fn an_appearance_is_the_profiles_until_it_is_kept_on_this_device() {
    let settings = ViewerSettings::default();
    let server = server_with(json!([row(
        "subtitle_appearance",
        json!({ "position": "top" }),
        "profile"
    )]));
    read_subtitles(&settings, &server);
    let choose = |given| change(&settings, &server, given).unwrap();
    let appearance = || settings.known().subtitles.appearance;
    choose(Change::SubtitleAppearance(sized("xxlarge")));
    assert_eq!(appearance(), of_profile(sized("xxlarge")));
    choose(Change::AppearanceOfThisDevice(true));
    assert_eq!(appearance(), Setting::of_this_device(sized("xxlarge")));
    choose(Change::SubtitleAppearance(sized("small")));
    assert_eq!(appearance(), Setting::of_this_device(sized("small")));
    assert_eq!(reads(&server), 1);
    choose(Change::AppearanceOfThisDevice(false));
    assert_eq!(reads(&server), 2);
    assert_eq!(appearance().value.position, "top");
    assert!(!appearance().device_override);

    let sent = stored(&server);
    let scopes: Vec<_> = sent
        .iter()
        .map(|text| text.split(' ').take(3).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        scopes,
        [
            "PUT subtitle_appearance profile",
            "PUT subtitle_appearance profile_device",
            "PUT subtitle_appearance profile_device",
            "DELETE subtitle_appearance profile_device",
        ]
    );
    let body: Value = serde_json::from_str(sent[0].splitn(4, ' ').last().unwrap()).unwrap();
    assert_eq!(
        body["value"],
        json!({
            "fontSize": "xxlarge", "fontFamily": "sans-serif", "fontColor": "#ffffff",
            "backgroundColor": "#000000", "backgroundStyle": "box", "backgroundOpacity": 75,
            "textOpacity": 100, "textOutline": false, "textOutlineColor": "#000000", "position": "bottom",
        })
    );
}

#[test]
fn an_older_server_gets_no_text_opacity() {
    let settings = ViewerSettings::default();
    let server = TestServer::start(|request| match request.method.as_str() {
        "GET" => ok(json!({ "items": [], "revision": 13 })),
        _ => Reply::status(204),
    });
    read_subtitles(&settings, &server);
    change(
        &settings,
        &server,
        Change::SubtitleAppearance(sized("small")),
    )
    .unwrap();
    assert!(!stored(&server)[0].contains("textOpacity"));
    assert!(!settings.known().subtitles.text_opacity_supported);
}
