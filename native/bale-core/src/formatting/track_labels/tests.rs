//! The labels of audio and subtitle tracks, partly under the names the checks had in C# (TvPlaybackFormattingTest.kt).

use serde_json::{Value, json};

use super::*;
use crate::formatting::test_files::file;

/// The Audio value of a file with these tracks.
fn audio(tracks: Value, selected: Option<i32>) -> String {
    let file = file(json!({ "audio_tracks": tracks }));
    audio_value_label(&file, selected, None).label
}

/// The Subtitles value of a file with these tracks, before it is known what Auto goes by.
fn subtitle(tracks: Value, selected: Option<i32>) -> String {
    let file = file(json!({ "subtitle_tracks": tracks }));
    subtitle_value_label(&file, selected, None).label
}

#[test]
fn audio_label_includes_language_codec_and_layout_with_an_auto_annotation() {
    let named =
        || json!([{ "language": "English", "codec": "EAC3", "layout": "5.1", "default": true }]);
    assert_eq!(audio(named(), None), "Auto: English · EAC3 · 5.1");
    assert_eq!(audio(named(), Some(0)), "English · EAC3 · 5.1");
    let tagged = json!([{ "language": "eng", "codec": "aac", "layout": "stereo" }]);
    assert_eq!(audio(tagged, None), "Auto: English · AAC · Stereo");
}

#[test]
fn audio_resolution_uses_selected_then_automatic_then_effective_then_default_then_first() {
    let of = |effective: i64, default: bool| {
        file(json!({ "effective_audio_track_index": effective,
            "audio_tracks": [{ "language": "eng", "default": default }, { "language": "fre" }] }))
    };
    let label = |file: &FileVersion, selected, automatic| {
        audio_value_label(file, selected, automatic).label
    };
    let french = of(1, true);
    assert_eq!(label(&french, None, None), "Auto: French");
    assert_eq!(label(&french, Some(0), None), "English");
    assert_eq!(label(&french, None, Some(0)), "Auto: English");
    assert_eq!(label(&french, Some(7), Some(7)), "French");
    assert_eq!(label(&of(7, true), None, None), "Auto: English");
    assert_eq!(label(&of(7, false), None, None), "Auto: English");
}

#[test]
fn audio_normalizes_codec_and_channel_count() {
    for (codec, channels, expected) in [
        ("e-ac-3", 6, "EAC3 · 5.1"),
        ("ac-3", 8, "AC3 · 7.1"),
        ("truehd", 2, "TrueHD · Stereo"),
        ("dts-hd", 1, "DTS · Mono"),
        ("flac", 4, "FLAC · 4ch"),
    ] {
        let tracks = json!([{ "codec": codec, "channels": channels }]);
        assert_eq!(audio(tracks, Some(0)), expected);
    }
}

#[test]
fn audio_omits_the_invariant_culture_as_a_language() {
    for language in ["iv", "IV", "und"] {
        let tracks = json!([{ "language": language, "codec": "aac", "channels": 2 }]);
        assert_eq!(audio(tracks, Some(0)), "AAC · Stereo", "{language}");
    }
}

#[test]
fn audio_falls_back_to_useful_title_then_track_number() {
    for (title, expected) in [
        ("Director Commentary", "Director Commentary"),
        ("Commentary (AC-3)", "Commentary"),
        ("ATSC A/52 AC-3", "Track 1"),
    ] {
        assert_eq!(audio(json!([{ "title": title }]), Some(0)), expected);
    }
}

#[test]
fn atmos_shows_in_the_selector_and_channels_in_the_details_line() {
    let file = file(json!({ "audio_tracks": [
        { "language": "eng", "codec": "eac3", "layout": "5.1 Atmos", "channels": 6 },
        { "title": "Director", "default": true },
        { "title": "AAC stereo" }] }));
    let value = |selected, automatic| audio_value_label(&file, selected, automatic);
    assert_eq!(value(Some(0), None).label, "English · EAC3 · Atmos");
    assert_eq!(
        value(Some(0), None).editorial.as_deref(),
        Some("English 5.1")
    );
    assert_eq!(value(None, None).label, "Auto: Director");
    assert_eq!(value(Some(9), Some(2)).label, "Track 3");
    assert_eq!(value(Some(-1), Some(0)).label, "English · EAC3 · Atmos");
}

#[test]
fn every_kind_of_pcm_is_pcm() {
    let names = ["pcm_s24le", "PCM_BLURAY", "lpcm", "adpcm_ms"]
        .map(|codec| normalized_audio_codec(Some(codec)).unwrap());
    assert_eq!(names, ["PCM", "PCM", "PCM", "ADPCM_MS"]);
}

#[test]
fn no_audio_tracks_are_unknown() {
    for none in [json!({ "audio_tracks": [] }), json!({})] {
        let value = audio_value_label(&file(none), None, None);
        assert_eq!(value, ValueLabel::plain("Unknown"));
    }
}

#[test]
fn channel_counts_name_the_usual_layouts() {
    let count = |channels| compact_layout(None, Some(channels), true).unwrap();
    assert_eq!(
        [1, 2, 6, 8, 3].map(count),
        ["Mono", "Stereo", "5.1", "7.1", "3ch"]
    );
    assert_eq!(
        compact_layout(Some(" quad "), Some(2), true).as_deref(),
        Some("quad")
    );
}

#[test]
fn subtitle_auto_without_context_is_bare_except_for_a_single_track() {
    let english = json!({ "language": "eng", "default": true });
    let two = json!([english, { "language": "fre" }]);
    assert_eq!(subtitle(two, None), "Auto");
    assert_eq!(subtitle(json!([english]), None), "English");
    assert_eq!(subtitle(json!([english]), Some(7)), "On");
    let no_list = file(json!({}));
    let label = |selected| subtitle_value_label(&no_list, selected, None).label;
    assert_eq!([None, Some(-1), Some(0)].map(label), ["Auto", "Off", "On"]);
}

#[test]
fn subtitle_auto_names_what_the_settings_resolve_to() {
    let file = file(
        json!({ "subtitle_tracks": [{ "language": "eng", "codec": "srt", "forced": true },
            { "language": "fre", "codec": "srt" }] }),
    );
    let auto = |language: &str, show_forced| {
        let context = AutoContext {
            preferred_language: Some(language.to_owned()),
            show_forced,
            audio_language: Some("eng".to_owned()),
            ..Default::default()
        };
        subtitle_value_label(&file, None, Some(&context))
    };
    assert_eq!(auto("fr", false).label, "Auto - French · SRT");
    assert_eq!(auto("fr", false).editorial.as_deref(), Some("French"));
    assert_eq!(auto("en", false), ValueLabel::off("Auto - None"));
    assert_eq!(auto("en", true).label, "Auto - English (Forced) · SRT");
}

#[test]
fn subtitle_picks_use_the_combined_index() {
    let file = file(json!({ "subtitle_tracks": [
        { "language": "en", "codec": "subrip", "title": "English SDH" },
        { "language": "es", "codec": "ass", "external": true, "forced": true }] }));
    let value = |selected| subtitle_value_label(&file, selected, None);
    assert_eq!(value(Some(0)).label, "Spanish (Forced) · ASS");
    assert_eq!(value(Some(1)).label, "English (SDH) · SRT");
    assert_eq!(value(Some(1)).editorial.as_deref(), Some("English"));
    assert_eq!(value(Some(-1)), ValueLabel::off("Off"));
    assert_eq!(value(Some(7)).label, "On");
    assert_eq!(value(None).label, "Auto");
}

#[test]
fn subtitle_selection_uses_combined_space_not_stream_or_catalog_index() {
    let tracks = || {
        json!([{ "language": "dan", "index": 2 }, { "language": "eng", "index": 3 },
            { "language": "dan", "external": true }, { "language": "swe", "external": true }])
    };
    let file = file(json!({ "subtitle_tracks": tracks() }));
    let combined = combined_subtitle_selection_indexes(&file.subtitle_tracks.unwrap());
    assert_eq!(combined, [2, 3, 0, 1]);
    assert_eq!(subtitle(tracks(), Some(3)), "English");
    assert_eq!(subtitle(tracks(), Some(1)), "Swedish");
}

#[test]
fn subtitle_badges_and_custom_titles_match_official() {
    for (language, title, forced, expected) in [
        (Some("fre"), None, true, "French (Forced)"),
        (Some("eng"), Some("English SDH"), false, "English (SDH)"),
        (Some("eng"), Some("EN - HI"), false, "English"),
        (None, Some("cc"), false, "Track 1 (SDH)"),
        (None, Some("Signs"), false, "Signs"),
    ] {
        let track = json!({ "language": language, "title": title, "forced": forced });
        assert_eq!(subtitle(json!([track]), Some(0)), expected);
    }
}

#[test]
fn subtitle_codec_names_are_compact() {
    for (codec, expected) in [
        ("subrip", "SRT"),
        ("ass", "ASS"),
        ("ssa", "SSA"),
        ("webvtt", "WebVTT"),
        ("hdmv_pgs_subtitle", "PGS"),
        ("dvd_subtitle", "VobSub"),
        ("mov_text", "TX3G"),
    ] {
        let label = subtitle(json!([{ "language": "eng", "codec": codec }]), Some(0));
        assert_eq!(label, format!("English · {expected}"));
    }
}

#[test]
fn subtitle_never_exposes_a_release_filename_as_its_title() {
    let title = "Film (2014) [Bluray-1080p x264]-GROUP.da.srt";
    let track = json!({ "codec": "srt", "title": title });
    assert_eq!(subtitle(json!([track]), None), "Track 1 · SRT");
}

#[test]
fn titles_that_repeat_known_facts_are_dropped() {
    let title = |title: &str| {
        let track = VersionSubtitleTrack {
            title: Some(title.to_owned()),
            language: Some("eng".to_owned()),
            codec: Some("subrip".to_owned()),
            ..Default::default()
        };
        meaningful_subtitle_title(&track)
    };
    for dropped in [
        "ENGLISH",
        "eng",
        "srt",
        "SubRip",
        "Forced",
        "a.srt",
        "x [y]",
        "0123456789012345678901234567 9",
    ] {
        assert_eq!(title(dropped), None, "{dropped}");
    }
    assert_eq!(title(" vtt ").as_deref(), Some("WebVTT"));
    // 28 UTF-16 units fit, 30 don't: an emoji counts twice.
    assert!(title(&"😀".repeat(14)).is_some() && title(&"😀".repeat(15)).is_none());
}

#[test]
fn only_an_embedded_track_without_a_codec_is_unplayable() {
    let of = |external, codec: Option<&str>| VersionSubtitleTrack {
        external,
        codec: codec.map(str::to_owned),
        ..Default::default()
    };
    assert!(is_unplayable_subtitle(&of(None, Some(" "))));
    assert!(is_unplayable_subtitle(&of(Some(false), None)));
    assert!(!is_unplayable_subtitle(&of(Some(true), None)));
    assert!(!is_unplayable_subtitle(&of(None, Some("srt"))));
}
