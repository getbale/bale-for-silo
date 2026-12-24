//! PlaybackEditionsTest.kt: editions own files, not quality labels.

use super::*;

fn labels(editions: &[Edition]) -> Vec<&str> {
    let labels = editions.iter().map(|edition| edition.label.as_str());
    labels.collect()
}

#[test]
fn labels_prefer_trimmed_raw_then_humanize_the_key() {
    for (raw, key, expected) in [
        (
            Some(" International "),
            Some("ignored"),
            Some("International"),
        ),
        (
            Some(" "),
            Some(" imax_extended-cut "),
            Some("IMAX Extended Cut"),
        ),
        (
            None,
            Some("__imax--extended_cut__"),
            Some("IMAX Extended Cut"),
        ),
        (None, Some("director's_cut"), Some("Director's Cut")),
        (None, Some(" "), None),
        (None, None, None),
    ] {
        assert_eq!(edition_label(raw, key).as_deref(), expected);
    }
}

#[test]
fn named_cuts_keep_their_files_and_catalog_order_even_with_identical_quality() {
    let files = files(json!([
        cut("10", "1080p", "theatrical"),
        cut("20", "1080p", "international"),
        cut("30", "2160p", "international")
    ]));
    let editions = playback_editions(&files, &[]);
    assert_eq!(labels(&editions), ["theatrical", "international"]);
    assert_eq!(editions[0].versions, [0]);
    assert_eq!(editions[1].versions, [1, 2]);
    assert_eq!(editions[1].file_ids, ["20", "30"]);
}

#[test]
fn missing_and_key_only_labels_remain_usable_with_one_edition_per_key() {
    let named = json!({ "file_id": "2", "edition_key": "imax_extended-cut", "edition_raw": " " });
    let two = files(json!([{ "file_id": "1" }, named]));
    assert_eq!(
        labels(&playback_editions(&two, &[])),
        ["Standard", "IMAX Extended Cut"]
    );
    let one = files(json!([{ "file_id": "1" }, { "file_id": "3" }]));
    assert_eq!(labels(&playback_editions(&one, &[])), ["Standard"]);
    assert!(playback_editions(&[], &[]).is_empty());
}

#[test]
fn variants_offer_the_first_parts_files_and_preserve_the_catalogs_across_all_parts() {
    let files = files(json!([{ "file_id": "30" }, { "file_id": "20" }, { "file_id": "10" }]));
    let of = |index: i64, ids: [&str; 2]| {
        let files = ids.map(|id| json!({ "file_id": id }));
        json!({ "part_index": index, "default_file_id": ids[0], "versions": files })
    };
    let variants = variants(
        json!([{ "variant_id": "international|single", "edition_key": "international",
        "edition_raw": " International ", "default_file_id": "30",
        "parts": [of(2, ["30", "40"]), of(1, ["10", "20"])] }]),
    );
    let expected = Edition {
        id: "international".to_owned(),
        label: "International".to_owned(),
        // Server order: the order of the catalog's versions, not of the part's list.
        versions: vec![1, 2],
        file_ids: ["30", "40", "10", "20"].map(str::to_owned).to_vec(),
    };
    assert_eq!(playback_editions(&files, &variants), [expected]);
}

#[test]
fn variants_are_authoritative_and_do_not_fall_back_to_another_part_or_ungrouped_files() {
    let files = files(json!([cut("10", "1080p", "theatrical")]));
    let unplayable = json!({ "parts": [{ "part_index": 2, "versions": [{ "file_id": "10" }] },
        { "part_index": 1, "versions": [{ "file_id": "missing" }] }] });
    let variants = variants(json!([{}, unplayable]));
    assert!(playback_editions(&files, &variants).is_empty());
    // Auto still has a file to play.
    let auto = VersionChoice {
        versions: &files,
        variants: &variants,
        ..Default::default()
    };
    assert_eq!(id(auto), "10");
}

#[test]
fn unknown_files_are_skipped_and_missing_indexes_mean_zero() {
    let files = files(json!([{ "file_id": "10" }, { "file_id": "20" },
        { "file_id": "10", "edition_key": "file-key", "edition_raw": "File label" }]));
    let first = json!({ "default_file_id": "missing",
        "versions": [{ "file_id": "unknown" }, { "file_id": "10" }, { "file_id": "20" }] });
    let variants = variants(
        json!([{ "variant_id": "server-group", "edition_key": "imax",
        "parts": [{ "part_index": 1, "versions": [{ "file_id": "20" }] }, first] }]),
    );
    let editions = playback_editions(&files, &variants);
    assert_eq!(labels(&editions), ["IMAX"]);
    // Of two files with the same id the last one counts.
    assert_eq!(editions[0].versions, [1, 2]);
}
