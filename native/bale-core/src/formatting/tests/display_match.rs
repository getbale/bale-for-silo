//! Bale's display resolution matching for Auto (docs/player-plan.md).

use super::*;

/// A file with one video track, labelled by the width of its frame as the server does.
fn video(id: &str, codec: &str, width: i64, height: i64) -> Value {
    let label = match width {
        1921.. => "2160p",
        1281.. => "1080p",
        _ => "720p",
    };
    json!({ "file_id": id, "resolution": label, "codec_video": codec,
        "video_tracks": [{ "codec": codec, "width": width, "height": height }] })
}

/// An 8-bit film at 24 frames a second.
fn hevc(id: &str, width: i64, height: i64) -> Value {
    let film = json!({ "bit_depth": 8, "frame_rate": "24000/1001" });
    with_track(video(id, "hevc", width, height), film)
}

fn with(mut file: Value, fields: Value) -> Value {
    let file_fields = file.as_object_mut().unwrap();
    file_fields.extend(fields.as_object().unwrap().clone());
    file
}

/// `file` with these fields on its video track.
fn with_track(mut file: Value, fields: Value) -> Value {
    let track = file["video_tracks"][0].take();
    file["video_tracks"][0] = with(track, fields);
    file
}

/// A hardware decoder's, up to 60 frames a second.
fn claim(codec: &str, bit_depths: &[i32], (width, height): (i32, i32)) -> DecodeClaim {
    DecodeClaim {
        codec: codec.to_owned(),
        bit_depths: bit_depths.to_vec(),
        max_width: Some(width),
        max_height: Some(height),
        max_frame_rate: Some(60.0),
        hardware: true,
        ..Default::default()
    }
}

fn hevc_4k() -> DecodeClaim {
    claim("hevc", &[8, 10], (3840, 2160))
}

fn hevc_1080() -> DecodeClaim {
    DecodeClaim {
        max_bitrate_kbps: Some(25_000),
        ..claim("hevc", &[8, 10], (1920, 1080))
    }
}

fn h264_1080() -> DecodeClaim {
    DecodeClaim {
        max_bitrate_kbps: Some(25_000),
        ..claim("h264", &[8], (1920, 1080))
    }
}

/// A decoder of the app's own.
fn av1_main_1080() -> DecodeClaim {
    DecodeClaim {
        profiles: vec!["main".to_owned()],
        hardware: false,
        ..claim("av1", &[8, 10], (1920, 1080))
    }
}

fn display(height: i32, claims: &[DecodeClaim]) -> DisplayMatch {
    DisplayMatch {
        display_max_height: height,
        video_decode: claims.to_vec(),
    }
}

/// Auto's file on a display of this height.
fn select(files: &[Value], height: i32, claims: &[DecodeClaim]) -> String {
    id(VersionChoice {
        versions: &self::files(json!(files)),
        display_match: Some(&display(height, claims)),
        ..Default::default()
    })
}

#[test]
fn a_1080_display_takes_the_1080_version_over_the_4k_one() {
    let files = [
        hevc("4k", 3840, 2160),
        hevc("1080", 1920, 1080),
        hevc("720", 1280, 720),
    ];
    assert_eq!(select(&files, 1080, &[hevc_4k()]), "1080");
    assert_eq!(select(&files, 1080, &[hevc_1080()]), "1080");
    let named = VersionChoice {
        versions: &self::files(json!(files)),
        display_match: Some(&display(1080, &[hevc_4k()])),
        preferred_quality: Some(" Auto "),
        ..Default::default()
    };
    assert_eq!(id(named), "1080");
}

#[test]
fn a_4k_display_takes_the_4k_version_only_when_a_claim_admits_it() {
    let files = [hevc("4k", 3840, 2160), hevc("1080", 1920, 1080)];
    assert_eq!(select(&files, 2160, &[hevc_4k()]), "4k");
    assert_eq!(select(&files, 2160, &[hevc_1080()]), "1080");
}

#[test]
fn with_nothing_at_or_below_the_display_the_smallest_version_above_it_wins() {
    let files = [hevc("4k", 3840, 2160), hevc("1080", 1920, 1080)];
    assert_eq!(select(&files, 720, &[hevc_4k()]), "1080");
    assert_eq!(select(&files, 720, &[]), "1080");
    // The smaller version wins even when only the larger one decodes; that only breaks a tie between versions of the same
    // height.
    let same = [
        with(
            video("mpeg2", "mpeg2video", 1920, 1080),
            json!({ "bitrate": 2 }),
        ),
        with(hevc("hevc", 1920, 1080), json!({ "bitrate": 1 })),
    ];
    assert_eq!(select(&same, 720, &[hevc_1080()]), "hevc");
    assert_eq!(select(&same, 720, &[]), "mpeg2");
}

#[test]
fn a_fitting_version_the_claims_do_not_admit_still_beats_one_above_the_display() {
    let files = [
        hevc("4k", 3840, 2160),
        video("720", "mpeg2video", 1280, 720),
    ];
    assert_eq!(select(&files, 1080, &[hevc_4k()]), "720");
    // With nothing decodable at or below the display, the server's order decides.
    let fitting = [
        video("1080", "mpeg2video", 1920, 1080),
        video("720", "vc1", 1280, 720),
    ];
    assert_eq!(select(&fitting, 1080, &[hevc_4k()]), "1080");
}

#[test]
fn a_version_with_another_codec_loses_to_one_a_claim_admits() {
    let eight_bit = |codec| with_track(video("h264", codec, 1280, 720), json!({ "bit_depth": 8 }));
    let claims = [h264_1080(), hevc_1080()];
    let files = [video("vc1", "vc1", 1920, 1080), eight_bit("h264")];
    assert_eq!(select(&files, 1080, &claims), "h264");
    // Codec aliases count as the claimed codec.
    let alias = [video("h265", "H265", 1920, 1080), eight_bit("avc")];
    assert_eq!(select(&alias, 1080, &claims), "h265");
}

#[test]
fn a_version_with_an_unclaimed_bit_depth_loses_to_one_a_claim_admits() {
    let of = |id, width, height, depth: Option<i32>| {
        with_track(
            video(id, "h264", width, height),
            json!({ "bit_depth": depth }),
        )
    };
    let auto = |depth| {
        let files = [of("1080", 1920, 1080, depth), of("720", 1280, 720, Some(8))];
        select(&files, 1080, &[h264_1080()])
    };
    assert_eq!(auto(Some(10)), "720");
    assert_eq!(auto(Some(8)), "1080");
    // An unknown bit depth doesn't reject.
    assert_eq!(auto(None), "1080");
}

/// Two files of the same size; `remux` says what the first one is.
fn remux_or_web(remux: Value, claim: DecodeClaim) -> String {
    let web = with(hevc("web", 1920, 1080), json!({ "bitrate": 8000 }));
    select(&[remux, web], 1080, &[claim])
}

#[test]
fn a_version_above_the_claimed_bitrate_loses_to_one_a_claim_admits() {
    let remux = |kbps: i64| with(hevc("remux", 1920, 1080), json!({ "bitrate": kbps }));
    assert_eq!(remux_or_web(remux(40_000), hevc_1080()), "web");
    // No bitrate bound.
    assert_eq!(remux_or_web(remux(40_000), hevc_4k()), "remux");
    assert_eq!(remux_or_web(remux(25_000), hevc_1080()), "remux");
}

#[test]
fn the_video_tracks_own_bitrate_counts_before_the_files_which_includes_audio() {
    // silo-server SourceVideoKbps: 24 Mbps of video in a 29 Mbps file fits a 25 Mbps claim.
    let remux = |kbps: i64| {
        let file = with(hevc("remux", 1920, 1080), json!({ "bitrate": 29_000 }));
        with_track(file, json!({ "bitrate": kbps }))
    };
    assert_eq!(remux_or_web(remux(24_000), hevc_1080()), "remux");
    assert_eq!(remux_or_web(remux(26_000), hevc_1080()), "web");
}

#[test]
fn a_bitrate_in_bits_per_second_is_read_as_kbps_like_the_server_does() {
    // silo-server normalizeBitrateKbpsV3: above 10,000,000 the value is bits per second.
    let remux = |bps: i64| with(hevc("remux", 1920, 1080), json!({ "bitrate": bps }));
    assert_eq!(remux_or_web(remux(24_000_000), hevc_1080()), "remux");
    assert_eq!(remux_or_web(remux(26_000_000), hevc_1080()), "web");
}

#[test]
fn a_version_above_the_claimed_frame_rate_loses_to_one_a_claim_admits() {
    for (frame_rate, expected) in [
        (Some("120"), "film"),
        (Some("60000/1001"), "fast"),
        (Some("59.94 fps"), "fast"),
        (Some("60"), "fast"),
        (Some("60.02"), "film"),
        (Some("120000/1001"), "film"),
        (None, "fast"),
        (Some("unknown"), "fast"),
        (Some("24/0"), "fast"),
    ] {
        let fast = with_track(
            hevc("fast", 1920, 1080),
            json!({ "frame_rate": frame_rate }),
        );
        let files = [fast, hevc("film", 1280, 720)];
        assert_eq!(
            select(&files, 1080, &[hevc_1080()]),
            expected,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn av1_needs_the_claimed_main_profile() {
    for (profile, expected) in [
        (Some("Main"), "av1"),
        (Some(" main "), "av1"),
        (Some("High"), "h264"),
        (Some("Professional"), "h264"),
        (Some(""), "h264"),
        (None, "h264"),
    ] {
        let of = |id, width, height, track| with_track(video(id, id, width, height), track);
        let av1 = json!({ "bit_depth": 10, "profile": profile });
        let h264 = json!({ "bit_depth": 8, "profile": "High" });
        let files = [of("av1", 1920, 1080, av1), of("h264", 1280, 720, h264)];
        let claims = [h264_1080(), av1_main_1080()];
        assert_eq!(select(&files, 1080, &claims), expected, "{profile:?}");
    }
}

#[test]
fn a_version_wider_or_taller_than_the_claim_loses_to_one_a_claim_admits() {
    // A 1080p label on a file wider than the claim: the track's dimensions decide.
    let wide = with(
        video("wide", "hevc", 2560, 1080),
        json!({ "resolution": "1080p" }),
    );
    let files = [
        with_track(wide, json!({ "bit_depth": 8 })),
        hevc("720", 1280, 720),
    ];
    assert_eq!(select(&files, 1080, &[hevc_1080()]), "720");
    assert_eq!(select(&files, 1080, &[hevc_4k()]), "wide");
}

#[test]
fn without_video_tracks_the_resolution_label_and_file_codec_decide() {
    let files = [
        json!({ "file_id": "4k", "resolution": "4K", "codec_video": "hevc" }),
        json!({ "file_id": "1080", "resolution": "1080p", "codec_video": "hevc" }),
        json!({ "file_id": "none", "resolution": "1080p", "bitrate": 90_000 }),
    ];
    assert_eq!(select(&files, 1080, &[hevc_1080()]), "1080");
    assert_eq!(select(&files, 2160, &[hevc_1080()]), "1080");
    assert_eq!(select(&files, 2160, &[hevc_4k()]), "4k");
    // No label: the first video track's height is the version's height.
    let unlabelled = |id, width, height| {
        with(
            video(id, "hevc", width, height),
            json!({ "resolution": null }),
        )
    };
    let files = [unlabelled("4k", 3840, 1600), unlabelled("1080", 1920, 800)];
    assert_eq!(select(&files, 1080, &[hevc_4k()]), "1080");
    assert_eq!(select(&files, 2160, &[hevc_4k()]), "4k");
}

#[test]
fn ties_keep_the_server_order_of_hdr_then_size_not_bitrate() {
    let of = |id, width, height, fields| with(hevc(id, width, height), fields);
    let files = [
        of("4k", 3840, 2160, json!({ "bitrate": 20_000 })),
        of(
            "low",
            1920,
            1080,
            json!({ "bitrate": 4000, "file_size": 9 }),
        ),
        of(
            "small",
            1920,
            1080,
            json!({ "bitrate": 8000, "file_size": 1 }),
        ),
        of(
            "large",
            1920,
            1080,
            json!({ "bitrate": 8000, "file_size": 2 }),
        ),
    ];
    assert_eq!(select(&files, 1080, &[hevc_1080()]), "low");
    assert_eq!(select(&files, 1080, &[]), "low");
    assert_eq!(select(&files[1..], 720, &[hevc_1080()]), "low");
}

#[test]
fn an_explicit_pick_comes_first_and_the_last_played_file_names_only_the_edition() {
    let files = three_hevc();
    let display = display(1080, &[hevc_1080()]);
    let of = |picked, last| {
        id(VersionChoice {
            versions: &files,
            display_match: Some(&display),
            file_id: picked,
            last_file_id: last,
            ..Default::default()
        })
    };
    assert_eq!(of(Some("4k"), None), "4k");
    assert_eq!(of(None, Some("4k")), "1080");
    assert_eq!(of(Some("720"), Some("4k")), "720");
    assert_eq!(of(Some("missing"), Some("missing")), "1080");
}

fn three_hevc() -> Vec<FileVersion> {
    files(json!([
        hevc("4k", 3840, 2160),
        hevc("1080", 1920, 1080),
        hevc("720", 1280, 720)
    ]))
}

/// The file for a preferred quality, with a display or, as in the official apps, without one.
fn preferring(quality: Option<&str>, display_match: Option<&DisplayMatch>) -> String {
    id(VersionChoice {
        versions: &three_hevc(),
        display_match,
        preferred_quality: quality,
        ..Default::default()
    })
}

#[test]
fn an_original_style_choice_ignores_the_display() {
    let display = display(1080, &[hevc_1080()]);
    for quality in ["original", " Original ", "source", "max"] {
        assert_eq!(preferring(Some(quality), Some(&display)), "4k", "{quality}");
    }
}

#[test]
fn a_resolution_cap_keeps_the_official_cap_logic() {
    let uhd = display(2160, &[hevc_4k()]);
    assert_eq!(preferring(Some("720p"), Some(&uhd)), "720");
    assert_eq!(preferring(Some("1080p"), Some(&uhd)), "1080");
    // An unsatisfied cap takes the closest version above it (DetailVersionSelector.kt).
    let hd = display(1080, &[hevc_1080()]);
    assert_eq!(preferring(Some("480p"), Some(&hd)), "720");
}

#[test]
fn no_match_is_the_official_highest_first_choice() {
    for quality in [None, Some("auto"), Some("original")] {
        assert_eq!(preferring(quality, None), "4k", "{quality:?}");
    }
    assert_eq!(preferring(Some("720p"), None), "720");
}

// Bale's display matching keeps the official Edition rule: the opening edition comes before the display fit.
#[test]
fn display_matching_ranks_only_inside_the_opening_cut() {
    let of = |id, resolution, key| with(cut(id, resolution, key), json!({ "codec_video": "hevc" }));
    // With Theatrical first, the display takes its 720p file despite the Extended cut fitting at 1080p.
    let files = [
        of("2", "2160p", "theatrical"),
        of("3", "720p", "theatrical"),
        of("1", "1080p", "extended"),
    ];
    assert_eq!(select(&files, 1080, &[hevc_4k()]), "3");
}

#[test]
fn display_matching_ranks_inside_the_edition_only() {
    let files = files(json!([
        cut("4", "2160p", "extended"),
        cut("1", "2160p", "theatrical"),
        cut("2", "1080p", "theatrical"),
        cut("3", "1080p", "extended")
    ]));
    let display = display(1080, &[hevc_4k()]);
    let auto = VersionChoice {
        versions: &files,
        display_match: Some(&display),
        ..Default::default()
    };
    // A 1080p display picks the edition's 1080p file, never another cut's.
    let extended = VersionChoice {
        edition_id: Some("extended"),
        ..auto
    };
    assert_eq!(id(extended), "3");
    let played = VersionChoice {
        last_file_id: Some("1"),
        ..auto
    };
    assert_eq!(id(played), "2");
    // Original ignores the display and takes the edition's best (the server's first).
    let original = VersionChoice {
        preferred_quality: Some("original"),
        ..extended
    };
    assert_eq!(id(original), "4");
}
