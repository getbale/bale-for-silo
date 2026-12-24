//! What a start is given.

use super::*;

fn film(own: Value) -> Title {
    let file = json!({ "file_id": "file",
        "audio_tracks": [{ "language": "eng", "codec": "eac3" }, { "language": "jpn", "codec": "eac3" }],
        "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }] });
    titled("m", "movie", json!([file]), own)
}

fn launch(
    file: Option<&str>,
    edition: Option<&str>,
    audio: Option<i32>,
    subtitle: Option<i32>,
) -> Value {
    json!({ "file_id": file, "edition_id": edition, "audio_index": audio, "subtitle_index": subtitle, "starts_over": false })
}

#[test]
fn up_next_starts_on_the_subtitle_detail_would_show_for_auto() {
    let mut choice = TitleChoice::default();
    // Unknown audio leaves the subtitle unresolved, as the page's value does.
    let saved =
        film(json!({ "effective_subtitle_language": "en", "effective_subtitle_mode": "always" }));
    assert_eq!(choice.starts_with(&saved), launch(None, None, None, None));
    // The series' saved choice (the player just saved it) comes back as the episode's effective subtitle.
    choice.set_viewer(viewer(json!("en"), Value::Null, &["eac3"]));
    assert_eq!(
        choice.starts_with(&saved),
        launch(None, None, None, Some(0))
    );
    // Nothing at all is "Auto · None", which starts Off explicitly.
    assert_eq!(
        choice.starts_with(&film(json!({}))),
        launch(None, None, None, Some(-1))
    );
    // No saved choice: the profile's subtitle settings decide. A saved Off wins over them.
    choice.set_viewer(viewer(json!("en"), subtitles("en", "always"), &["eac3"]));
    assert_eq!(
        choice.starts_with(&film(json!({}))),
        launch(None, None, None, Some(0))
    );
    let off = film(json!({ "effective_subtitle_mode": "off" }));
    assert_eq!(choice.starts_with(&off), launch(None, None, None, Some(-1)));
}

#[test]
fn launch_index_sends_what_the_subtitles_value_shows() {
    // Combined space: externals first, so the embedded English track after one external is index 1.
    let mixed = json!([{ "file_id": "file", "subtitle_tracks": [
        { "language": "spa", "codec": "subrip", "external": true }, { "language": "eng", "codec": "ass" }] }]);
    let own = json!({ "effective_subtitle_language": "en", "effective_subtitle_mode": "always" });
    let movie = titled("m", "movie", mixed, own);
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(Value::Null, Value::Null, &[]));
    assert_eq!(choice.subtitles_of(&movie), "Auto · English · ASS");
    assert_eq!(
        choice.starts_with(&movie),
        launch(None, None, None, Some(1))
    );
}

#[test]
fn auto_never_starts_on_a_subtitle_the_server_cannot_show() {
    // Android 461240c6d: an embedded track with no codec (an unrecognised S_TEXT/WEBVTT) is refused by the server. Auto
    // starts on the external SRT instead, or on none.
    let of = |tracks: Value| {
        let own =
            json!({ "effective_subtitle_language": "en", "effective_subtitle_mode": "always" });
        titled(
            "m",
            "movie",
            json!([{ "file_id": "file", "subtitle_tracks": tracks }]),
            own,
        )
    };
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(Value::Null, Value::Null, &[]));
    let both =
        of(json!([{ "language": "eng" }, { "language": "eng", "codec": "srt", "external": true }]));
    assert_eq!(choice.starts_with(&both), launch(None, None, None, Some(0)));
    let only = of(json!([{ "language": "eng" }]));
    assert_eq!(
        choice.starts_with(&only),
        launch(None, None, None, Some(-1))
    );
}

#[test]
fn a_start_keeps_the_pages_picks_and_resolves_only_an_auto_subtitle() {
    let movie = film(json!({}));
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(json!("en"), subtitles("en", "always"), &["eac3"]));
    choice.pick(&movie, &edition(""));
    choice.pick(&movie, &version(Some("file")));
    choice.pick(&movie, &audio(0));
    assert_eq!(
        choice.starts_with(&movie),
        launch(Some("file"), Some(""), Some(0), Some(0))
    );
    choice.pick(&movie, &subtitle(-1));
    assert_eq!(
        choice.starts_with(&movie),
        launch(Some("file"), Some(""), Some(0), Some(-1))
    );
}

#[test]
fn an_extra_starts_on_its_file_with_the_subtitle_the_settings_resolve_to() {
    let extra = film(json!({ "type": "extra" }));
    let starts = |settings: Value, file: &str| -> Value {
        let audio = json!({ "decode_codecs": ["eac3"], "passthrough": null });
        let auto = json!({ "audio_language": "en", "subtitles": settings, "audio": audio });
        let question = json!({ "viewer": { "match": null, "auto": auto }, "file": file });
        let answer = extra.answer("launch", question.to_string().as_bytes());
        serde_json::from_slice(&answer.unwrap().unwrap()).unwrap()
    };
    let english = || subtitles("en", "always");
    let on_its_file = |subtitle| launch(Some("file"), None, None, Some(subtitle));
    assert_eq!(starts(english(), "file"), on_its_file(0));
    // No subtitle index at all is what a start without subtitles sends.
    assert_eq!(starts(Value::Null, "file"), on_its_file(-1));
    // A file that isn't there leaves it to Auto.
    assert_eq!(starts(english(), "gone"), launch(None, None, None, Some(0)));
}

#[test]
fn an_auto_subtitle_follows_the_audio_picked_for_the_series() {
    // "Subtitles for foreign audio only" follows the audio that will play: a pick for the series the server hasn't answered
    // with yet decides it.
    let files = || {
        json!([{ "file_id": "file",
            "audio_tracks": [{ "language": "eng", "codec": "eac3" }, { "language": "jpn", "codec": "eac3" }],
            "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }] }])
    };
    let (first, second) = (episode("e1", files()), episode("e2", files()));
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(json!("en"), subtitles("en", "auto"), &["eac3"]));
    assert_eq!(
        choice.starts_with(&second),
        launch(None, None, None, Some(-1))
    );
    choice.pick(&first, &audio(1));
    assert_eq!(
        choice.starts_with(&second),
        launch(None, None, None, Some(0))
    );
}

#[test]
fn a_saved_point_follows_the_edition_across_versions() {
    let cut = |id: &str, key: Option<&str>| json!({ "file_id": id, "edition_key": key });
    let all = || json!([cut("1", None), cut("2", None), cut("3", Some("extended"))]);
    let saved = |versions: Value, file: Option<&str>, key: Option<&str>| {
        let watched =
            json!({ "position_seconds": 600, "last_file_id": file, "last_edition_key": key });
        titled("m", "movie", versions, json!({ "user_data": watched }))
    };
    let starts_over = |title: &Title, file: Option<&str>| {
        let mut choice = TitleChoice::default();
        choice.pick(title, &version(file));
        choice.of(title).starts_over()
    };
    let movie = saved(all(), Some("1"), Some("extended"));
    // Auto plays the extended edition, which has another clock than the file the position is of.
    assert!(starts_over(&movie, None));
    assert!(!starts_over(&movie, Some("2")));
    assert!(starts_over(&movie, Some("3")));
    assert!(!starts_over(
        &saved(all(), Some("4"), Some("extended")),
        None
    ));
    let extended = || json!([cut("3", Some("extended"))]);
    assert!(starts_over(&saved(extended(), Some("4"), Some("")), None));
    // Nothing is known of the file it was of, or of any.
    assert!(!starts_over(&saved(extended(), Some("4"), None), None));
    assert!(!starts_over(&saved(extended(), None, None), None));
    assert!(!starts_over(&saved(json!([]), Some("4"), Some("")), None));
    assert!(!starts_over(
        &saved(extended(), None, Some(" extended ")),
        None
    ));
}

#[test]
fn a_saved_point_follows_the_same_part_and_presentation_across_encodes() {
    let part = |id: &str, index: i64, group: &str| {
        json!({ "file_id": id, "presentation_part_index": index, "presentation_group_key": group,
            "presentation_part_total": 2 })
    };
    let files = json!([
        part("1", 1, "cut"),
        part("2", 2, "cut"),
        part("3", 2, "cut"),
        part("4", 2, "other")
    ]);
    let watched = json!({ "user_data": { "position_seconds": 600, "last_file_id": "2" } });
    let movie = titled("m", "movie", files, watched);
    let starts_over = |file: &str| {
        let mut choice = TitleChoice::default();
        choice.pick(&movie, &version(Some(file)));
        choice.of(&movie).starts_over()
    };
    assert!(starts_over("1"));
    assert!(starts_over("4"));
    assert!(!starts_over("3"));
}
