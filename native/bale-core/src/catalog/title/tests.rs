//! What the comparison with C# (TitleFeedTests.cs) does not see: the files' own text, and that every kind of page knows
//! its own questions only.

use std::sync::Arc;

use crate::catalog::Page;
use crate::catalog::title::Title;

fn page(answer: &str) -> Page {
    Page::Title(Arc::new(
        Title::read(answer.as_bytes(), "https://s").unwrap(),
    ))
}

fn files(answer: &str) -> String {
    let files = page(answer).call("playback", b"null").unwrap();
    String::from_utf8(files).unwrap()
}

#[test]
fn the_files_stay_the_servers_own_words() {
    let versions = r#"[ {"file_id": "1", "duration": 1.50, "new": {"a": [1e2]}}, 7 ]"#;
    let answer = format!(r#"{{"title": "t", "versions": {versions}, "type": "movie"}}"#);
    let expected = format!(r#"{{"versions":{versions},"playback_variants":null}}"#);
    assert_eq!(files(&answer), expected);
    for none in ["{}", "null", "[]", ""] {
        assert_eq!(files(none), r#"{"versions":null,"playback_variants":null}"#);
    }
}

#[test]
fn a_file_loses_only_the_value_nothing_can_read() {
    let answer = r#"{"versions": [{"file_id": "1", "file_name": "half \ud83d"}], "playback_variants": [1e999]}"#;
    let expected =
        r#"{"versions":[{"file_id": "1", "file_name": null}],"playback_variants":[null]}"#;
    assert_eq!(files(answer), expected);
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
    let title = Title::read(answer.as_bytes(), "https://s").unwrap();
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
        let title = Title::read(none.as_bytes(), "https://s").unwrap();
        assert!(
            title.versions().is_empty() && title.variants().is_empty(),
            "{none}"
        );
    }
}

#[test]
fn a_title_is_no_landing() {
    let title = page("{}");
    let landing = Page::of_rows(Vec::new());
    assert!(title.call("rows", b"null").is_err());
    assert!(landing.call("playback", b"null").is_err());

    let restore = |page: &Page, other| page.edit(Some(other), "restore", br#"{"content_id":"x"}"#);
    assert!(restore(&landing, &landing).is_ok());
    assert!(restore(&landing, &title).is_err());
    assert!(restore(&title, &landing).is_err());
}
