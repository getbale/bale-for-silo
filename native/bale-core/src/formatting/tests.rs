//! Which file a page shows and Play starts, under the names the checks had in C# (DetailVersionSelectorTest.kt,
//! TvDetailVersionSelectionTest.kt, TvPlaybackFormattingTest.kt).

use serde_json::{Value, json};

use super::test_files::{file, files, variants};
use super::*;

/// The chosen file.
fn id(choice: VersionChoice) -> String {
    let file = choice.version().expect("a file");
    file.file_id.clone().expect("a file with an id")
}

fn cut(id: &str, resolution: &str, key: &str) -> Value {
    json!({ "file_id": id, "resolution": resolution, "edition_key": key, "edition_raw": key })
}

/// Theatrical in 4K and 1080p, Extended in 1080p only.
fn cuts() -> Value {
    json!([
        cut("3", "1080p", "extended"),
        cut("1", "2160p", "theatrical"),
        cut("2", "1080p", "theatrical")
    ])
}

/// A part of a film, or of one of its cuts.
fn part(id: &str, index: i64, key: Option<&str>) -> Value {
    json!({ "file_id": id, "resolution": "1080p", "edition_key": key, "presentation_kind": "multipart_movie",
        "presentation_part_index": index })
}

/// The server's group of a cut's files: those of its first part, then of the next one.
fn variant(key: Option<&str>, parts: &[&[&str]]) -> Value {
    let part = |(index, ids): (usize, &&[&str])| {
        let files = ids.iter().map(|id| json!({ "file_id": id }));
        json!({ "part_index": index + 1, "versions": files.collect::<Value>() })
    };
    json!({ "edition_key": key, "parts": parts.iter().enumerate().map(part).collect::<Value>() })
}

fn three_sizes() -> Vec<FileVersion> {
    files(
        json!([{ "file_id": "4k", "resolution": "2160p" }, { "file_id": "1080", "resolution": "1080p" },
        { "file_id": "720", "resolution": "720p" }]),
    )
}

// DetailVersionSelectorTest.kt (Android ecd342310).
#[test]
fn opening_edition_follows_variant_order_then_catalog_order() {
    let files = files(json!([
        cut("2", "2160p", "extended"),
        cut("1", "1080p", "standard")
    ]));
    let variants = variants(json!([
        variant(Some("standard"), &[&["1"]]),
        variant(Some("extended"), &[&["2"]])
    ]));
    for quality in [None, Some("1080p")] {
        let auto = VersionChoice {
            versions: &files,
            preferred_quality: quality,
            ..Default::default()
        };
        assert_eq!(id(auto), "2");
        let grouped = VersionChoice {
            variants: &variants,
            ..auto
        };
        assert_eq!(id(grouped), "1");
    }
}

#[test]
fn nothing_played_opens_on_the_first_cut_and_a_picked_one_keeps_auto_inside_it() {
    let files = files(cuts());
    let auto = VersionChoice {
        versions: &files,
        ..Default::default()
    };
    assert_eq!(id(auto), "3");
    // Even when another cut is better.
    let extended = VersionChoice {
        edition_id: Some("extended"),
        ..auto
    };
    assert_eq!(id(extended), "3");
}

#[test]
fn the_last_played_edition_opens_with_its_best_file_for_the_preference() {
    let mut all = cuts();
    let last = |files: &Value, file: &str, key: Option<&str>, quality: Option<&str>| {
        id(VersionChoice {
            versions: &self::files(files.clone()),
            last_file_id: Some(file),
            last_edition_key: key,
            preferred_quality: quality,
            ..Default::default()
        })
    };
    assert_eq!(last(&all, "3", None, None), "3");
    // History names the cut, the preference names the file.
    assert_eq!(last(&all, "2", None, None), "1");
    assert_eq!(last(&all, "1", None, Some("1080p")), "2");
    assert_eq!(last(&all, "99", Some("extended"), None), "3");
    assert_eq!(last(&all, "3", Some("theatrical"), None), "1");
    assert_eq!(last(&all, "3", Some("imax"), None), "3");
    // A present "" names the unnamed edition.
    let unnamed = json!({ "file_id": "5", "resolution": "720p" });
    all.as_array_mut().unwrap().push(unnamed);
    assert_eq!(last(&all, "3", Some(""), None), "5");
}

// choice.spec.bs (Roku 3e7ee3a): a last played edition still wins, and Auto stays inside it.
#[test]
fn a_last_played_edition_still_wins_over_the_name() {
    let files = files(json!([
        cut("201", "1080p", "standard"),
        cut("202", "2160p", "extended"),
        cut("203", "720p", "extended")
    ]));
    let auto = VersionChoice {
        versions: &files,
        preferred_quality: Some("auto"),
        ..Default::default()
    };
    assert_eq!(id(auto), "201");
    let by_key = VersionChoice {
        last_edition_key: Some("extended"),
        ..auto
    };
    let by_file = VersionChoice {
        last_file_id: Some("203"),
        ..auto
    };
    let picked = VersionChoice {
        edition_id: Some("extended"),
        ..auto
    };
    assert_eq!([by_key, by_file, picked].map(id), ["202", "202", "202"]);
}

#[test]
fn the_last_played_file_picks_only_its_edition_not_the_file() {
    let files = three_sizes();
    let last = |file, quality| {
        id(VersionChoice {
            versions: &files,
            last_file_id: Some(file),
            preferred_quality: Some(quality),
            ..Default::default()
        })
    };
    assert_eq!(last("720", "auto"), "4k");
    assert_eq!(last("720", "original"), "4k");
    assert_eq!(last("4k", "1080p"), "1080");
}

#[test]
fn a_picked_file_wins_and_a_missing_one_leaves_it_to_auto() {
    let files = files(cuts());
    let picked = |file, edition| {
        id(VersionChoice {
            versions: &files,
            file_id: Some(file),
            edition_id: edition,
            last_file_id: Some("3"),
            ..Default::default()
        })
    };
    assert_eq!(picked("2", None), "2");
    assert_eq!(picked("2", Some("theatrical")), "2");
    assert_eq!(picked("2", Some("extended")), "2");
    assert_eq!(picked("missing", None), "3");
    assert_eq!(picked("missing", Some("theatrical")), "1");
    assert!(VersionChoice::default().version().is_none());
}

#[test]
fn auto_filters_known_files_in_server_order() {
    let first =
        || json!({ "file_id": "1", "resolution": "1080p", "hdr": false, "file_size": 1000 });
    let second =
        || json!({ "file_id": "2", "resolution": "2160p", "hdr": true, "file_size": 9000 });
    let lower = || json!({ "file_id": "3", "resolution": "720p" });
    let unknown = || json!({ "file_id": "4", "resolution": "", "file_size": 9000 });
    let auto = |versions: Value, quality: &str| {
        id(VersionChoice {
            versions: &files(versions),
            preferred_quality: Some(quality),
            ..Default::default()
        })
    };
    assert_eq!(auto(json!([unknown(), first(), second()]), "auto"), "1");
    assert_eq!(auto(json!([second(), first()]), "auto"), "2");
    assert_eq!(auto(json!([second(), lower(), first()]), "1080p"), "3");
    assert_eq!(auto(json!([second(), first(), unknown()]), "720p"), "1");
    // An unknown resolution is a last resort.
    assert_eq!(auto(json!([unknown(), second()]), "1080p"), "2");
    assert_eq!(auto(json!([unknown(), second()]), "auto"), "2");
    assert_eq!(auto(json!([unknown()]), "1080p"), "4");
}

#[test]
fn auto_uses_the_preferred_quality_or_the_closest_above_it() {
    let files = three_sizes();
    let auto = |quality: Option<&str>| {
        id(VersionChoice {
            versions: &files,
            preferred_quality: quality,
            ..Default::default()
        })
    };
    for best in [
        None,
        Some(""),
        Some("auto"),
        Some(" Original "),
        Some("source"),
        Some("max"),
        Some("unknown"),
    ] {
        assert_eq!(auto(best), "4k", "{best:?}");
    }
    assert_eq!(auto(Some("1080p")), "1080");
    assert_eq!(auto(Some("720p")), "720");
    assert_eq!(auto(Some("480p")), "720");
}

#[test]
fn auto_keeps_the_servers_order_for_every_resolution_label() {
    // The server's order: resolution, HDR, file size.
    let files = files(json!([
        { "file_id": "size", "resolution": "UHD", "bitrate": 2, "file_size": 2 },
        { "file_id": "small", "resolution": "4K", "bitrate": 1, "file_size": 1 },
        { "file_id": "bitrate", "resolution": "2160p", "bitrate": 2, "file_size": 1 },
        { "file_id": "big-low", "resolution": "720p", "bitrate": 100, "file_size": 100 }]));
    let auto = VersionChoice {
        versions: &files,
        ..Default::default()
    };
    assert_eq!(id(auto), "size");
    let capped = VersionChoice {
        preferred_quality: Some("1080p"),
        ..auto
    };
    assert_eq!(id(capped), "big-low");
}

#[test]
fn numeric_resolution_labels_rank_by_their_actual_height() {
    assert_eq!(resolution_rank(Some("540p")), 540);
    assert_eq!(resolution_rank(Some("360")), 360);
    let files = files(
        json!([{ "file_id": "a", "resolution": "540p" }, { "file_id": "b", "resolution": "480p" },
        { "file_id": "c", "resolution": "360p" }]),
    );
    let auto = VersionChoice {
        versions: &files,
        ..Default::default()
    };
    assert_eq!(id(auto), "a");
    let capped = VersionChoice {
        preferred_quality: Some("480p"),
        ..auto
    };
    assert_eq!(id(capped), "b");
}

#[test]
fn with_no_file_at_the_preference_auto_takes_the_closest_above() {
    let mut all = cuts();
    let theatrical = |files: &Value, quality| {
        id(VersionChoice {
            versions: &self::files(files.clone()),
            edition_id: Some("theatrical"),
            preferred_quality: Some(quality),
            ..Default::default()
        })
    };
    assert_eq!(theatrical(&all, "720p"), "2");
    // A preference that names no resolution reads as Auto.
    assert_eq!(theatrical(&all, "high"), "1");
    let smallest = cut("4", "720p", "theatrical");
    all.as_array_mut().unwrap().push(smallest);
    assert_eq!(theatrical(&all, "480p"), "4");
}

#[test]
fn auto_ranks_every_presentation_of_the_cut() {
    let final_cut = Some("final_cut");
    let files = files(json!([
        cut("20", "2160p", "final_cut"),
        part("11", 1, final_cut),
        part("12", 2, final_cut)
    ]));
    let variants = variants(json!([
        variant(final_cut, &[&["20"]]),
        variant(final_cut, &[&["11"], &["12"]])
    ]));
    let last = |file, in_progress| {
        id(VersionChoice {
            versions: &files,
            variants: &variants,
            last_file_id: Some(file),
            in_progress,
            ..Default::default()
        })
    };
    assert_eq!(last("11", false), "20");
    assert_eq!(last("12", true), "12");
    let editions = playback_editions(&files, &variants);
    assert_eq!(editions.len(), 1);
    assert_eq!(editions[0].versions, [0, 1]);
    assert_eq!(editions[0].file_ids, ["20", "11", "12"]);
}

#[test]
fn resume_stays_on_the_later_part_of_a_multi_part_edition() {
    let files = files(json!([part("10", 1, None), part("11", 2, None)]));
    let variants = variants(json!([variant(None, &[&["10"], &["11"]])]));
    let auto = VersionChoice {
        versions: &files,
        ..Default::default()
    };
    let resumed = VersionChoice {
        last_file_id: Some("11"),
        in_progress: true,
        ..auto
    };
    for variants in [&variants[..], &[]] {
        assert_eq!(
            id(VersionChoice {
                variants,
                ..resumed
            }),
            "11"
        );
        let picked = VersionChoice {
            variants,
            edition_id: Some(""),
            ..resumed
        };
        assert_eq!(id(picked), "11");
        assert_eq!(id(VersionChoice { variants, ..auto }), "10");
        // Finished (no saved position): a rewatch starts at part 1.
        let finished = VersionChoice {
            variants,
            in_progress: false,
            ..resumed
        };
        assert_eq!(id(finished), "10");
    }
}

#[test]
fn dolby_vision_detection_matches_official_codec_tokens() {
    for (codec, expected) in [
        ("dvhe.08.06", true),
        ("dvh1", true),
        ("dva1", true),
        ("dvav", true),
        ("Dolby Vision", true),
        ("hevc", false),
        ("dvd", false),
    ] {
        let of_file = file(json!({ "codec_video": codec }));
        let of_track = file(json!({ "video_tracks": [{ "codec": "hevc" }, { "codec": codec }] }));
        assert_eq!(is_dolby_vision(&of_file), expected, "{codec}");
        assert_eq!(is_dolby_vision(&of_track), expected, "{codec}");
    }
}

mod display_match;
mod editions;
