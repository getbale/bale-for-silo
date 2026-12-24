//! The values of "…" and the details line.

use super::*;

fn film(id: &str, kind: &str) -> Title {
    let file = json!({ "file_id": "file", "resolution": "2160p", "hdr": true,
        "audio_tracks": [{ "language": "eng", "codec": "eac3", "layout": "5.1" }],
        "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }] });
    title(id, kind, json!([file]))
}

fn shown(values: &Option<Summary>) -> Option<(&str, &str, &str)> {
    let values = values.as_ref()?;
    Some((&values.version, &values.audio, &values.subtitles))
}

#[test]
fn choosing_tracks_feeds_the_existing_hero_readout() {
    let mut choice = TitleChoice::default();
    let movie = title("movie", "movie", json!([file("file")]));
    choice.pick(&movie, &audio(1));
    choice.pick(&movie, &subtitle(-1));
    let values = choice.values(&movie, Some(&movie), false).unwrap();
    assert_eq!(
        (values.audio.as_str(), values.subtitles.as_str()),
        ("Japanese · AC3 · 5.1", "Off")
    );
    assert_eq!(values.details_line(), "Japanese 5.1 · Subtitles off");
}

#[test]
fn nothing_automatic_is_named_before_the_viewers_settings_are_known() {
    let mut choice = TitleChoice::default();
    let movie = film("m", "movie");
    let values = choice.values(&movie, Some(&movie), false);
    assert_eq!(
        shown(&values),
        Some(("Auto · 4K · HDR", "Auto", "English · SRT"))
    );
    assert_eq!(values.unwrap().details_line(), "Subtitles English · 4K");
    choice.set_viewer(viewer(json!("en"), Value::Null, &["eac3"]));
    let values = choice.values(&movie, Some(&movie), false);
    assert_eq!(
        shown(&values),
        Some((
            "Auto · 4K · HDR",
            "Auto · English · EAC3 · 5.1",
            "Auto · None"
        ))
    );
    assert_eq!(
        values.unwrap().details_line(),
        "English 5.1 · Subtitles off · 4K"
    );
}

#[test]
fn server_subtitle_preferences_and_effective_audio_beat_profile_fallbacks() {
    let tracks =
        json!([{ "language": "eng", "codec": "eac3", "layout": "5.1" }, { "language": "fre" }]);
    let files = json!([{ "file_id": "file", "effective_audio_track_index": 1, "audio_tracks": tracks,
        "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }] }]);
    let own = json!({ "effective_subtitle_language": "en", "effective_subtitle_mode": "always" });
    let movie = titled("m", "movie", files, own);
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(
        json!("en"),
        subtitles("fr", "off"),
        &["aac", "eac3"],
    ));
    assert_eq!(choice.audio_of(&movie), "Auto · French");
    assert_eq!(choice.subtitles_of(&movie), "Auto · English · SRT");
}

#[test]
fn device_audio_ordinal_feeds_the_readout_and_the_same_subtitle_auto_context() {
    let tracks = json!([{ "language": "eng", "codec": "eac3", "layout": "5.1" },
        { "language": "spa", "codec": "ac3", "channels": 6 }]);
    let files = json!([{ "file_id": "file", "resolution": "1080p", "audio_tracks": tracks,
        "subtitle_tracks": [{ "language": "es", "codec": "srt" }] }]);
    let own = json!({ "effective_subtitle_language": "es", "effective_subtitle_mode": "auto" });
    let movie = titled("m", "movie", files, own);
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(json!("es"), Value::Null, &["aac", "ac3", "eac3"]));
    assert_eq!(choice.audio_of(&movie), "Auto · Spanish · AC3 · 5.1");
    assert_eq!(choice.subtitles_of(&movie), "Auto · None");
    assert_eq!(
        choice.of(&movie).summary().unwrap().details_line(),
        "Spanish 5.1 · Subtitles off · HD"
    );
    choice.pick(&movie, &audio(0));
    assert_eq!(choice.subtitles_of(&movie), "Auto · Spanish · SRT");
    assert_eq!(
        choice.of(&movie).summary().unwrap().details_line(),
        "English 5.1 · Subtitles Spanish · HD"
    );
}

#[test]
fn server_effective_ordinal_wins_without_capabilities_and_invalid_indexes_fall_back_to_device_policy()
 {
    let of = |effective: i64| {
        let tracks = json!([{ "language": "en", "codec": "aac", "channels": 2 },
            { "language": "es", "codec": "ac3", "channels": 6 }]);
        let file = json!({ "file_id": "f", "effective_audio_track_index": effective, "audio_tracks": tracks });
        title("m", "movie", json!([file]))
    };
    let mut choice = TitleChoice::default();
    assert_eq!(choice.of(&of(1)).automatic_audio(), Some(1));
    assert_eq!(choice.of(&of(-1)).automatic_audio(), None);
    choice.set_viewer(viewer(json!("en"), Value::Null, &["aac", "ac3"]));
    assert_eq!(choice.of(&of(1)).automatic_audio(), Some(1));
    assert_eq!(choice.of(&of(7)).automatic_audio(), Some(0));
    assert_eq!(choice.of(&of(-1)).automatic_audio(), Some(0));
}

#[test]
fn pending_auto_reset_does_not_let_stale_effective_audio_replace_the_resolved_ordinal() {
    let tracks = json!([{ "language": "eng", "codec": "eac3", "layout": "5.1" },
        { "language": "spa", "codec": "ac3", "channels": 6 }]);
    let files = json!([{ "file_id": "file", "effective_audio_track_index": 1, "audio_tracks": tracks,
        "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }] }]);
    let own = json!({ "effective_subtitle_language": "en", "effective_subtitle_mode": "auto" });
    let movie = titled("m", "movie", files, own);
    let mut choice = TitleChoice::default();
    choice.set_viewer(viewer(json!("en"), Value::Null, &["aac", "eac3"]));
    choice.pick(&movie, &audio(None));
    assert_eq!(choice.audio_of(&movie), "Auto · English · EAC3 · 5.1");
    assert_eq!(choice.subtitles_of(&movie), "Auto · None");
}

#[test]
fn next_up_retains_settled_values_until_loading_ends_and_never_leaks_across_titles() {
    let mut choice = TitleChoice::default();
    for kind in ["series", "season"] {
        let series = title(kind, kind, json!([]));
        assert_eq!(choice.values(&series, None, true), None);
        let (first, second) = (
            film("e1", "episode"),
            title("e2", "episode", json!([{ "resolution": "1080p" }])),
        );
        let settled = choice.values(&series, Some(&first), false);
        assert_eq!(shown(&settled).unwrap().0, "Auto · 4K · HDR");
        assert_eq!(choice.values(&series, None, true), settled);
        assert_eq!(choice.values(&series, Some(&second), true), settled);
        let next = choice.values(&series, Some(&second), false);
        assert_eq!(shown(&next).unwrap().0, "Auto · 1080P");
        // Settled on an episode without values: those stay too.
        assert_eq!(choice.values(&series, None, false), None);
        assert_eq!(choice.values(&series, Some(&first), true), None);
        let other = title("other", kind, json!([]));
        assert_eq!(choice.values(&other, Some(&first), true), settled);
        // A title that plays itself is never on the way to another one.
        let movie = title("movie", "movie", json!([{ "resolution": "720p" }]));
        assert_eq!(
            shown(&choice.values(&movie, Some(&movie), true)).unwrap().0,
            "Auto · 720P"
        );
    }
}

#[test]
fn missing_version_has_no_values_but_missing_metadata_uses_auto() {
    let mut choice = TitleChoice::default();
    let empty = title("m", "movie", json!([]));
    assert_eq!(choice.values(&empty, Some(&empty), false), None);
    assert_eq!(choice.of(&empty).selectors(), Default::default());
    assert_eq!(choice.of(&empty).menu(SelectorKind::Subtitles), None);
    let unknown = title("m", "movie", json!([{}]));
    let values = choice.values(&unknown, Some(&unknown), false);
    assert_eq!(shown(&values), Some(("Auto", "Auto", "Auto")));
    assert_eq!(values.unwrap().details_line(), "");
}

#[test]
fn the_displays_match_decides_autos_file() {
    let files = json!([{ "file_id": "4k", "resolution": "2160p", "codec_video": "hevc" },
        { "file_id": "hd", "resolution": "1080p", "codec_video": "h264" }]);
    let movie = title("m", "movie", files);
    let mut choice = TitleChoice::default();
    let shown = |choice: &mut TitleChoice| {
        choice
            .of(&movie)
            .version()
            .unwrap()
            .file_id
            .clone()
            .unwrap()
    };
    assert_eq!(shown(&mut choice), "4k");
    let display = json!({ "display_max_height": 1080, "video_decode": [] });
    choice.set_viewer(serde_json::from_value(json!({ "match": display, "auto": null })).unwrap());
    assert_eq!(shown(&mut choice), "hd");
    choice.pick(&movie, &version(Some("4k")));
    assert_eq!(shown(&mut choice), "4k");
}
