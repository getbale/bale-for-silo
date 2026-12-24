//! What the comparison with C# (TitleFeedTests.cs) does not see: what the choice of a file and its tracks goes by, and
//! that every kind of page knows its own questions only.

use std::sync::Arc;

use crate::catalog::Page;
use crate::catalog::title::{Flag, Title};
use crate::models::SubtitleTrackSignature;

fn read(answer: &str) -> Title {
    Title::read(answer.as_bytes(), "https://s").unwrap()
}

#[test]
fn the_viewers_last_file_and_subtitle_settings_come_from_the_answer() {
    let title = read(
        r#"{ "user_data": { "last_file_id": "2", "last_edition_key": "" }, "effective_subtitle_language": "fr",
        "effective_subtitle_mode": "always", "effective_show_forced_subtitles": true,
        "effective_subtitle_track_signature": { "source": "external", "language": "fra", "codec": "srt",
            "label": "Full", "forced": false, "hearing_impaired": true, "new": 1 } }"#,
    );
    assert_eq!(title.last_file_id.as_deref(), Some("2"));
    // The unnamed edition is one of them.
    assert_eq!(title.last_edition_key.as_deref(), Some(""));
    assert_eq!(title.effective_subtitle_language.as_deref(), Some("fr"));
    assert_eq!(title.effective_subtitle_mode.as_deref(), Some("always"));
    assert_eq!(title.effective_show_forced_subtitles, Some(true));
    let text = |text: &str| Some(text.to_owned());
    let signature = SubtitleTrackSignature {
        source: text("external"),
        language: text("fra"),
        codec: text("srt"),
        label: text("Full"),
        forced: Some(false),
        hearing_impaired: Some(true),
    };
    assert_eq!(title.effective_subtitle_track_signature, Some(signature));

    for none in [
        "{}",
        r#"{ "user_data": null, "effective_subtitle_language": null, "effective_subtitle_mode": null,
            "effective_show_forced_subtitles": null, "effective_subtitle_track_signature": null }"#,
        r#"{ "user_data": { "last_file_id": 2, "last_edition_key": [] }, "effective_subtitle_language": 1,
            "effective_subtitle_mode": {}, "effective_show_forced_subtitles": "yes",
            "effective_subtitle_track_signature": "x" }"#,
    ] {
        let title = read(none);
        assert_eq!(
            (title.last_file_id, title.last_edition_key),
            (None, None),
            "{none}"
        );
        let (language, mode) = (
            title.effective_subtitle_language,
            title.effective_subtitle_mode,
        );
        assert_eq!((language, mode), (None, None), "{none}");
        assert_eq!(title.effective_show_forced_subtitles, None, "{none}");
        assert_eq!(title.effective_subtitle_track_signature, None, "{none}");
    }
}

#[test]
fn a_file_loses_only_the_value_nothing_can_read() {
    let title = read(
        r#"{"versions": [{"file_id": "1", "container": "half \ud83d"}, {"file_id": "2", "file_size": 1e999}],
        "playback_variants": [1e999, {"edition_key": "x"}]}"#,
    );
    let [first, second] = title.versions() else {
        panic!("{:?}", title.versions());
    };
    assert_eq!(
        (first.file_id.as_deref(), &first.container),
        (Some("1"), &None)
    );
    assert_eq!(
        (second.file_id.as_deref(), second.file_size),
        (Some("2"), None)
    );
    let editions = title.variants().iter();
    let editions: Vec<_> = editions.map(|v| v.edition_key.as_deref()).collect();
    assert_eq!(editions, [None, Some("x")]);
}

/// As the generated client reads them, but that a value of another kind loses only itself (it made that client give up
/// the whole list).
#[test]
fn a_files_values_are_read_one_by_one() {
    let answer = r#"{ "versions": [
        { "file_id": "1", "bitrate": 1.5, "resolution": 7, "hdr": "yes", "file_size": 9000000000, "container": "mkv",
          "container": null, "new": {},
          "video_tracks": [{ "height": 1080, "width": 19.5, "codec": "hevc" }], "audio_tracks": [7, { "codec": "aac" }],
          "subtitle_tracks": {}, "chapters": [{ "start_seconds": 1.25 }, null], "intro": { "start": 0, "end": "x" },
          "credits": 7, "presentation_part_total": 2 },
        null, "x", { "file_id": "2", "audio_tracks": null }],
      "playback_variants": [{ "edition_key": "", "parts": [{ "part_index": 1,
        "versions": [{ "file_id": "2", "bitrate": 1.5 }, { "file_id": 3 }] }] }] }"#;
    let title = read(answer);
    let versions = title.versions();
    assert_eq!(versions.len(), 4);
    let first = &versions[0];
    assert_eq!((first.bitrate, first.hdr), (None, None));
    assert_eq!(
        (&first.resolution, first.file_size),
        (&None, Some(9_000_000_000))
    );
    assert_eq!(first.container.as_deref(), Some("mkv"));
    assert_eq!(first.presentation_part_total, Some(2));
    let video = &first.video_tracks.as_ref().unwrap()[0];
    assert_eq!((video.height, video.width), (Some(1080), None));
    // A track is named by its place, so one that can't be read keeps it.
    let audio = first.audio_tracks.as_ref().unwrap();
    assert_eq!(audio.len(), 2);
    assert_eq!(
        (&audio[0].codec, audio[1].codec.as_deref()),
        (&None, Some("aac"))
    );
    assert!(first.subtitle_tracks.as_ref().unwrap().is_empty());
    let chapters = first.chapters.as_ref().unwrap();
    assert_eq!((chapters.len(), chapters[0].start_seconds), (2, Some(1.25)));
    let intro = first.intro.as_ref().unwrap();
    assert_eq!((intro.start, intro.end), (Some(0.0), None));
    assert!(versions[1].file_id.is_none() && versions[2].file_id.is_none());
    assert!(versions[3].audio_tracks.is_none());
    assert_eq!(
        title.version(Some("2")).unwrap().file_id.as_deref(),
        Some("2")
    );

    let variant = &title.variants()[0];
    assert_eq!(variant.edition_key.as_deref(), Some(""));
    let part = &variant.parts.as_ref().unwrap()[0];
    let files = part.versions.as_ref().unwrap();
    assert_eq!(
        (files[0].file_id.as_deref(), &files[1].file_id),
        (Some("2"), &None)
    );

    for none in [
        "{}",
        "null",
        "[]",
        "",
        r#"{"versions": 7, "playback_variants": "x"}"#,
    ] {
        let title = read(none);
        assert!(
            title.versions().is_empty() && title.variants().is_empty(),
            "{none}"
        );
    }
}

#[test]
fn a_title_takes_the_watched_state_of_a_later_read_and_keeps_everything_else() {
    let mut shown = read(
        r#"{ "content_id": "m", "type": "movie", "title": "Shown", "versions": [{ "file_id": "f1" }, { "file_id": "f2" }],
            "user_data": { "position_seconds": 600, "duration_seconds": 6000, "last_file_id": "f1" } }"#,
    );
    let points = |title: &Title| (title.resume_seconds, title.playback_position_seconds);
    assert_eq!(points(&shown), (Some(600.0), Some(600.0)));
    let later = read(
        r#"{ "content_id": "m", "type": "movie", "title": "Read", "user_data": { "last_file_id": "f2" },
            "user_state": { "played": true } }"#,
    );
    // Added to the watchlist while the read ran.
    shown.flags.in_watchlist = true;
    shown.take_watched(&later, &[Flag::Watchlist]);
    let flags = &shown.flags;
    assert_eq!(
        (flags.in_watchlist, flags.is_favorite, flags.played),
        (true, false, true)
    );
    assert_eq!(points(&shown), (None, None));
    assert_eq!(shown.last_file_id.as_deref(), Some("f2"));
    assert_eq!((shown.title.as_str(), shown.versions().len()), ("Shown", 2));
}

#[test]
fn a_title_is_no_landing() {
    let title = Page::Title(Arc::new(read("{}")));
    let landing = Page::of_rows(Vec::new());
    assert!(title.call("rows", b"null").is_err());
    assert!(landing.call("files", b"null").is_err());

    let restore = |page: &Page, other| page.edit(Some(other), "restore", br#"{"content_id":"x"}"#);
    assert!(restore(&landing, &landing).is_ok());
    assert!(restore(&landing, &title).is_err());
    assert!(restore(&title, &landing).is_err());
}
