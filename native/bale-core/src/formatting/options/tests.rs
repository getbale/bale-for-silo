//! The rows of the selectors and which of them open, partly under the names the checks had in C#
//! (TvPlaybackFormattingTest.kt, TvPlaybackSelectorRow.kt, PlaybackEditionsTest.kt).

use serde_json::{Value, json};

use super::*;
use crate::formatting::test_files::{files, variants};

fn auto(versions: &[FileVersion]) -> MenuChoice<'_> {
    MenuChoice {
        version: VersionChoice {
            versions,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// `choice` with this file picked.
fn picking<'a>(file: &'a str, choice: MenuChoice<'a>) -> MenuChoice<'a> {
    MenuChoice {
        version: VersionChoice {
            file_id: Some(file),
            ..choice.version
        },
        ..choice
    }
}

fn rows(kind: SelectorKind, choice: &MenuChoice) -> Vec<SelectorOption> {
    selector_menu(kind, choice).options
}

fn opens(kind: SelectorKind, choice: &MenuChoice) -> bool {
    selector_menu(kind, choice).interactive
}

fn titles(rows: &[SelectorOption]) -> Vec<&str> {
    rows.iter().map(|row| row.title.as_str()).collect()
}

fn tracks(rows: &[SelectorOption]) -> Vec<Option<i32>> {
    rows.iter().map(|row| row.track_index).collect()
}

fn file_ids(rows: &[SelectorOption]) -> Vec<Option<&str>> {
    rows.iter().map(|row| row.file_id.as_deref()).collect()
}

/// The only checked row.
fn checked(rows: &[SelectorOption]) -> &SelectorOption {
    let checked = rows.iter().filter(|row| row.is_selected);
    let [row] = checked.collect::<Vec<_>>()[..] else {
        panic!("not one checked row: {rows:?}");
    };
    row
}

/// A file whose second audio track is the one the server plays.
fn two_audio_tracks() -> Value {
    json!({ "file_id": "file", "effective_audio_track_index": 1, "audio_tracks": [
        { "language": "eng", "codec": "aac", "channels": 2, "title": "Main", "default": true },
        { "language": "jpn", "codec": "ac3", "layout": "5.1", "title": "Director Commentary" }] })
}

fn cut(id: &str, resolution: &str, key: &str, name: &str) -> Value {
    json!({ "file_id": id, "resolution": resolution, "edition_key": key, "edition_raw": name })
}

#[test]
fn single_version_does_not_open_but_single_audio_and_no_subtitle_tracks_do() {
    let one_track = files(json!([{ "file_id": "file", "audio_tracks": [{ "language": "eng" }] }]));
    let one_track = auto(&one_track);
    assert!(!opens(SelectorKind::Version, &one_track));
    assert!(opens(SelectorKind::Audio, &one_track));
    assert!(opens(SelectorKind::Subtitles, &one_track));
    let no_tracks = files(json!([{ "file_id": "empty" }]));
    assert!(!opens(SelectorKind::Audio, &auto(&no_tracks)));
    assert!(opens(SelectorKind::Subtitles, &auto(&no_tracks)));
    let two = files(json!([two_audio_tracks(), { "file_id": "other" }]));
    assert!(opens(SelectorKind::Version, &auto(&two)));
}

#[test]
fn nothing_is_interactive_without_a_version() {
    let none = auto(&[]);
    assert_eq!(selector_states(&none.version), SelectorStates::default());
    for kind in [
        SelectorKind::Version,
        SelectorKind::Audio,
        SelectorKind::Subtitles,
        SelectorKind::Edition,
    ] {
        assert!(!opens(kind, &none), "{kind:?}");
    }
    assert_eq!(titles(&rows(SelectorKind::Audio, &none)), ["Auto"]);
}

#[test]
fn auto_is_the_only_checked_audio_option_until_a_manual_ordinal_is_picked() {
    let files = files(json!([two_audio_tracks()]));
    let auto = auto(&files);
    let menu = rows(SelectorKind::Audio, &auto);
    assert_eq!(titles(&menu), ["Auto", "English", "Japanese"]);
    assert_eq!(checked(&menu).title, "Auto");
    let details: Vec<_> = menu.iter().map(|row| row.detail.as_str()).collect();
    assert_eq!(
        details,
        [
            "Use your Playback audio preference",
            "Main · AAC · Stereo · Default",
            "Director Commentary · AC3 · 5.1 · Preferred"
        ]
    );
    let picked = MenuChoice {
        audio_index: Some(1),
        ..auto
    };
    let menu = rows(SelectorKind::Audio, &picked);
    assert_eq!(checked(&menu).track_index, Some(1));
}

#[test]
fn audio_rows_name_the_track_and_its_badges() {
    let files = files(
        json!([{ "file_id": "a", "effective_audio_track_index": 1, "audio_tracks": [
            { "language": "en", "codec": "truehd", "layout": "7.1", "title": "Commentary", "default": true },
            { "codec": "aac", "title": "AAC" }] }]),
    );
    let menu = rows(SelectorKind::Audio, &auto(&files));
    assert_eq!(titles(&menu), ["Auto", "English", "Track 2"]);
    assert_eq!(menu[1].detail, "Commentary · TrueHD · 7.1 · Default");
    assert_eq!(menu[2].detail, "AAC · Preferred");
}

#[test]
fn version_menu_includes_auto_then_catalog_order_with_full_labels_and_decimal_sizes() {
    let mut file = two_audio_tracks();
    let known = json!({ "resolution": "2160p", "codec_video": "hevc", "hdr": true, "container": "mkv",
        "file_size": 8_589_934_592i64 });
    let file_fields = file.as_object_mut().unwrap();
    file_fields.extend(known.as_object().unwrap().clone());
    let files = files(json!([file]));
    let menu = rows(SelectorKind::Version, &picking("file", auto(&files)));
    assert_eq!(titles(&menu), ["Auto", "4K · HEVC · HDR · AC3"]);
    assert_eq!(menu[0].detail, "Best match for this device");
    assert_eq!(menu[1].detail, "HEVC · MKV · 8.59 GB");
    assert_eq!(checked(&menu).file_id.as_deref(), Some("file"));
}

#[test]
fn sorted_subtitle_groups_keep_combined_identity_not_catalog_or_stream_index() {
    let files = files(json!([{ "file_id": "file", "subtitle_tracks": [
        { "index": 10, "language": "eng", "codec": "pgs", "title": "SDH" },
        { "index": 0, "language": "fre", "codec": "srt", "external": true },
        { "index": 12, "language": "en", "codec": "srt", "title": "forced", "forced": true },
        { "index": 13, "language": "en", "codec": "srt" },
        { "index": 14, "codec": "srt" }] }]));
    let choice = MenuChoice {
        subtitle_index: Some(0),
        preferred_subtitle_language: Some("fr"),
        ..auto(&files)
    };
    let menu = rows(SelectorKind::Subtitles, &choice);
    assert_eq!(
        titles(&menu),
        [
            "Auto", "Off", "French", "English", "English", "English", "Track 5"
        ]
    );
    let expected = [None, Some(-1), Some(0), Some(3), Some(2), Some(1), Some(4)];
    assert_eq!(tracks(&menu), expected);
    assert_eq!(menu[2].detail, "SRT · External");
    assert_eq!(menu[4].detail, "SRT · Forced");
    assert_eq!(menu[5].detail, "PGS · SDH");
    assert_eq!(checked(&menu).title, "French");
}

#[test]
fn subtitles_sort_by_preference_then_name_then_format() {
    let files = files(
        json!([{ "file_id": "a", "subtitle_tracks": [{ "codec": "srt" },
        { "language": "fr", "codec": "srt" }, { "language": "en", "codec": "pgs" },
        { "language": "en", "codec": "srt", "title": "SDH" }, { "language": "en", "codec": "srt" },
        { "language": "da" }] }]),
    );
    let choice = MenuChoice {
        subtitle_index: Some(4),
        preferred_subtitle_language: Some("fre"),
        ..auto(&files)
    };
    let menu = rows(SelectorKind::Subtitles, &choice);
    assert_eq!(
        titles(&menu),
        [
            "Auto", "Off", "French", "Danish", "English", "English", "English", "Track 1"
        ]
    );
    assert_eq!(tracks(&menu)[2..], [1, 5, 4, 3, 2, 0].map(Some));
    assert!(menu[4].is_selected && menu[5].detail == "SRT · SDH");
    assert!(!menu[3].is_enabled && menu[3].detail == "Unsupported format");
}

#[test]
fn subtitle_sorting_uses_catalog_forced_flag_but_display_also_recognizes_forced_title() {
    let files = files(json!([{ "file_id": "file", "subtitle_tracks": [
        { "language": "eng", "codec": "srt", "title": "forced" }, { "language": "eng", "codec": "srt" },
        { "language": "eng", "codec": "srt", "forced": true }] }]));
    let menu = rows(SelectorKind::Subtitles, &auto(&files));
    assert_eq!(
        tracks(&menu),
        [None, Some(-1), Some(0), Some(1), Some(2)],
        "{menu:?}"
    );
    assert_eq!(menu[2].detail, "SRT · Forced");
}

#[test]
fn editions_show_their_auto_file_and_scope_the_versions() {
    let files = files(
        json!([{ "file_id": "1", "resolution": "1080p" }, { "file_id": "2", "resolution": "720p" },
            cut("3", "2160p", "imax", "IMAX")]),
    );
    let auto = auto(&files);
    let editions = rows(SelectorKind::Edition, &auto);
    assert!(opens(SelectorKind::Edition, &auto));
    assert_eq!(titles(&editions), ["Standard", "IMAX"]);
    assert_eq!(editions[0].detail, "1080P");
    assert_eq!(checked(&editions).title, "Standard");
    assert!(opens(SelectorKind::Version, &auto));
    let versions = rows(SelectorKind::Version, &auto);
    assert_eq!(titles(&versions), ["Auto", "1080P", "720P"]);
}

#[test]
fn one_key_shows_no_edition_and_offers_every_file_under_auto() {
    let files = files(json!([
        cut("10", "1080p", "one", "Theatrical"),
        cut("20", "1080p", " one ", "THEATRICAL")
    ]));
    let auto = auto(&files);
    assert!(!opens(SelectorKind::Edition, &auto));
    assert!(opens(SelectorKind::Version, &auto));
    let menu = rows(SelectorKind::Version, &auto);
    assert_eq!(file_ids(&menu), [None, Some("10"), Some("20")]);
    assert_eq!(checked(&menu).title, "Auto");
}

#[test]
fn scoped_version_options_keep_auto_and_edition_rows_show_their_auto_file() {
    let files = files(json!([
        cut("10", "1080p", "theatrical", "Theatrical"),
        cut("30", "2160p", "international", "International"),
        cut("20", "1080p", "international", "International")
    ]));
    let mut played = auto(&files);
    played.version.last_file_id = Some("20");
    assert!(opens(SelectorKind::Edition, &played));
    assert!(opens(SelectorKind::Version, &played));
    let versions = rows(SelectorKind::Version, &played);
    assert_eq!(file_ids(&versions), [None, Some("30"), Some("20")]);
    assert_eq!(checked(&versions).title, "Auto");
    let editions = rows(SelectorKind::Edition, &played);
    assert_eq!(titles(&editions), ["Theatrical", "International"]);
    let current = checked(&editions);
    assert_eq!(current.edition_id.as_deref(), Some("international"));
    // History picks the cut; Auto picks its best file.
    assert_eq!(current.detail, "4K");
    let picked = rows(SelectorKind::Version, &picking("30", played));
    assert_eq!(checked(&picked).file_id.as_deref(), Some("30"));
}

#[test]
fn single_file_edition_keeps_version_non_interactive_despite_other_editions_files() {
    let files = files(json!([
        cut("10", "1080p", "theatrical", "Theatrical"),
        cut("20", "1080p", "international", "International")
    ]));
    let auto = auto(&files);
    assert!(opens(SelectorKind::Edition, &auto));
    assert!(!opens(SelectorKind::Version, &auto));
    let menu = rows(SelectorKind::Version, &auto);
    assert_eq!(file_ids(&menu), [None, Some("10")]);
}

#[test]
fn later_part_identifies_edition_but_quality_options_stay_on_its_first_part() {
    let files = files(
        json!([{ "file_id": "10" }, { "file_id": "20" }, { "file_id": "30" }, { "file_id": "40" }]),
    );
    let of = |ids: &[&str]| -> Value {
        let files = ids.iter().map(|id| json!({ "file_id": id }));
        files.collect()
    };
    let variants = variants(json!([{ "parts": [{ "versions": of(&["40"]) }] },
        { "edition_key": "extended", "edition_raw": "Extended", "parts": [
            { "part_index": 2, "versions": of(&["30"]) }, { "part_index": 1, "versions": of(&["10", "20"]) }] }]));
    let mut played = auto(&files);
    played.version.variants = &variants;
    played.version.last_file_id = Some("30");
    let editions = rows(SelectorKind::Edition, &played);
    let current = checked(&editions);
    assert_eq!(
        (current.title.as_str(), current.edition_id.as_deref()),
        ("Extended", Some("extended"))
    );
    let versions = rows(SelectorKind::Version, &played);
    assert_eq!(file_ids(&versions), [None, Some("10"), Some("20")]);
    assert_eq!(checked(&versions).title, "Auto");
}

#[test]
fn a_file_of_no_edition_counts_as_one_of_the_first() {
    let files = files(json!([{ "file_id": "10" }, { "file_id": "20" }, { "file_id": "99" }]));
    let of = |key: &str, id: &str| json!({ "edition_key": key, "parts": [{ "part_index": 1, "versions": [{ "file_id": id }] }] });
    let variants = variants(json!([of("theatrical", "10"), of("extended", "20")]));
    let mut choice = auto(&files);
    choice.version.variants = &variants;
    let picked = |file| {
        let editions = rows(SelectorKind::Edition, &picking(file, choice));
        checked(&editions).title.clone()
    };
    assert_eq!(picked("20"), "Extended");
    assert_eq!(picked("99"), "Theatrical");
}
