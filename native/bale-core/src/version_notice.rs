//! Ported from `PlaybackVersionNotice.Describe`: the passive notice for an explicit version pick the
//! server replaced with another file. The notice's timing state stays in C#.

use serde::Deserialize;

use crate::dotnet::{eq_ignore_case, is_blank, lower};
use crate::formatting;
use crate::models::{DecodeClaim, FileVersion, PlaybackPlan};
use crate::software_decode::normalize_codec;

#[derive(Deserialize)]
pub struct DescribeArgs {
    plan: PlaybackPlan,
    /// The Detail selection's file id: only that proves an explicit pick.
    picked_file_id: Option<String>,
    /// The console's decode claims; `None` skips the "can't play directly" explanation.
    video_decode: Option<Vec<DecodeClaim>>,
}

pub fn describe_args(args: &DescribeArgs, versions: &[FileVersion]) -> Option<String> {
    let claims = args.video_decode.as_deref();
    describe(&args.plan, args.picked_file_id.as_deref(), claims, versions)
}

/// `picked`: the file that the viewer picked. `claims`: what the console decodes; without them nothing is said of that.
pub fn describe(
    plan: &PlaybackPlan,
    picked: Option<&str>,
    claims: Option<&[DecodeClaim]>,
    versions: &[FileVersion],
) -> Option<String> {
    let effective = effective_file_id(plan);
    // Auto resolves a file id for Start too; only the Detail selection proves an explicit pick.
    if is_blank(picked) || is_blank(effective) || picked == effective {
        return None;
    }
    let find = |id: Option<&str>| versions.iter().find(|v| v.file_id.as_deref() == id);
    let (asked, played) = (find(picked), find(effective));
    let requested_label = resolution(asked, None);
    let source = plan.source.as_ref();
    let output_height = if eq_ignore_case(plan.delivery.as_deref(), "original_http") {
        source.and_then(|s| s.height)
    } else {
        plan.effective_recipe
            .as_ref()
            .and_then(|r| r.height)
            .or(source.and_then(|s| s.height))
    };
    let played_label = resolution(played, output_height);
    let prefix = match &played_label {
        None => "Playing another version".to_owned(),
        Some(label) if played_label == requested_label => {
            format!("Playing another {label} version")
        }
        Some(label) => format!("Playing {label}"),
    };
    let selected = match &requested_label {
        None => "the selected version".to_owned(),
        Some(label) => format!("the selected {label} version"),
    };

    // These are the successful plan's quality constraints, not the discarded file's refusal. Do not
    // echo server messages: they are free-form and can contain private request data.
    let reason = plan.decision_reason.as_deref().map(lower);
    let capped = plan
        .degradation_warnings
        .iter()
        .flatten()
        .any(|warning| warning.code.as_deref() == Some("bandwidth_cap_applied"));
    let suffix = match reason.as_deref() {
        _ if reason.as_deref() == Some("quality_bandwidth_cap") || capped => {
            " — limited by the playback bandwidth cap.".to_owned()
        }
        Some("quality_bandwidth_limit") => " — adjusted for the connection speed.".to_owned(),
        Some("quality_fixed_rung") => " — using the selected playback quality.".to_owned(),
        Some("quality_device_limit") => " — adjusted for this console's video limits.".to_owned(),
        _ if asked.is_some_and(|version| {
            has_video_codec(version)
                && claims.is_some_and(|claims| !formatting::decodes(version, claims))
        }) =>
        {
            format!(" — this console can't play {selected} directly.")
        }
        // planAlternateVersionV3 returns the alternate's reason (often validated_original_playback),
        // not the original 4K-policy/codec/subtitle refusal. Stay neutral when that cause is absent.
        _ if played_label == requested_label => " instead of the one selected.".to_owned(),
        _ => format!(" instead of {selected}."),
    };
    Some(prefix + &suffix)
}

pub fn effective_file_id(plan: &PlaybackPlan) -> Option<&str> {
    plan.effective_media_file_id.as_deref().or(plan
        .source
        .as_ref()
        .and_then(|s| s.media_file_id.as_deref()))
}

fn has_video_codec(version: &FileVersion) -> bool {
    let first = version
        .video_tracks
        .as_ref()
        .and_then(|tracks| tracks.first());
    normalize_codec(
        first
            .and_then(|t| t.codec.as_deref())
            .or(version.codec_video.as_deref()),
    )
    .is_some()
}

/// Only bounded numeric facts and fixed labels, never a file name or arbitrary label.
fn resolution(version: Option<&FileVersion>, output_height: Option<i64>) -> Option<String> {
    let rank = version.map_or(0, |version| {
        formatting::resolution_rank(version.resolution.as_deref())
    });
    let track_height = version
        .and_then(|version| version.video_tracks.as_ref()?.first()?.height)
        .unwrap_or(0);
    let height = match output_height {
        Some(h) if h > 0 => h,
        _ if rank > 0 => i64::from(rank),
        _ => track_height,
    };
    match height {
        2160 => Some("4K".to_owned()),
        4320 => Some("8K".to_owned()),
        1..=9999 => Some(format!("{height}p")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::models::VideoTrack;

    fn version(id: &str, codec: &str, height: i64) -> FileVersion {
        let is_4k = height == 2160;
        let track = VideoTrack {
            codec: Some(codec.to_owned()),
            width: Some(if is_4k { 3840 } else { 1920 }),
            height: Some(height),
            bit_depth: Some(10),
            frame_rate: Some("24".to_owned()),
            profile: Some("main".to_owned()),
            ..VideoTrack::default()
        };
        FileVersion {
            video_tracks: Some(vec![track]),
            ..file(
                id,
                codec,
                if is_4k {
                    "4K".to_owned()
                } else {
                    format!("{height}p")
                },
            )
        }
    }

    fn file(id: &str, codec: &str, resolution: String) -> FileVersion {
        FileVersion {
            file_id: Some(id.to_owned()),
            codec_video: Some(codec.to_owned()),
            resolution: Some(resolution),
            ..FileVersion::default()
        }
    }

    fn versions() -> [FileVersion; 2] {
        [
            version("picked", "av1", 2160),
            version("played", "hevc", 1080),
        ]
    }

    /// The server plays the other file, unless `changes` say something else.
    fn plan(changes: Value) -> PlaybackPlan {
        let mut plan = json!({ "delivery": "original_http", "requested_media_file_id": "picked",
            "effective_media_file_id": "played", "decision_reason": "validated_original_playback",
            "source": { "media_file_id": "played", "height": 1080, "video_codec": "hevc" } });
        let changes = changes.as_object().unwrap().clone();
        plan.as_object_mut().unwrap().extend(changes);
        serde_json::from_value(plan).unwrap()
    }

    fn claim(codec: &str, bit_depths: &[i32], (width, height): (i32, i32)) -> DecodeClaim {
        DecodeClaim {
            codec: codec.to_owned(),
            bit_depths: bit_depths.to_vec(),
            max_width: Some(width),
            max_height: Some(height),
            max_frame_rate: Some(60.0),
            ..DecodeClaim::default()
        }
    }

    /// A console that decodes AV1 up to this size.
    fn claims(av1: (i32, i32)) -> [DecodeClaim; 2] {
        [
            claim("av1", &[8, 10], av1),
            claim("hevc", &[8, 10], (3840, 2160)),
        ]
    }

    fn notice(plan: &PlaybackPlan, claims: Option<&[DecodeClaim]>) -> Option<String> {
        describe(plan, Some("picked"), claims, &versions())
    }

    #[test]
    fn a_picked_file_that_the_console_cant_decode_is_explained() {
        let small = claims((1920, 1080));
        let text = "Playing 1080p — this console can't play the selected 4K version directly.";
        assert_eq!(notice(&plan(json!({})), Some(&small)).unwrap(), text);
        // One of a codec it doesn't have at all too.
        let files = [
            version("picked", "unsupported", 2160),
            version("played", "hevc", 1080),
        ];
        let text = describe(&plan(json!({})), Some("picked"), Some(&small), &files);
        assert!(text.unwrap().contains("this console can't play"));
    }

    #[test]
    fn one_that_it_decodes_is_not_blamed_on_the_console() {
        let text = "Playing 1080p instead of the selected 4K version.";
        let large = claims((3840, 2160));
        assert_eq!(notice(&plan(json!({})), Some(&large)).unwrap(), text);
        assert_eq!(notice(&plan(json!({})), None).unwrap(), text);
    }

    #[test]
    fn auto_says_nothing() {
        for picked in [None, Some("")] {
            assert_eq!(describe(&plan(json!({})), picked, None, &versions()), None);
        }
    }

    #[test]
    fn the_same_file_in_another_size_is_no_other_version() {
        let plan = plan(
            json!({ "effective_media_file_id": "picked", "delivery": "server_transcode_hls",
            "decision_reason": "quality_device_limit", "effective_recipe": { "height": 720 } }),
        );
        assert_eq!(notice(&plan, None), None);
    }

    #[test]
    fn the_plans_file_counts_before_its_sources_and_the_asked_one() {
        let same = plan(json!({ "effective_media_file_id": "picked" }));
        assert_eq!(notice(&same, None), None);
        // A later request doesn't undo what the viewer picked.
        let later = plan(json!({ "requested_media_file_id": "played" }));
        assert!(notice(&later, None).is_some());
        let of_source = plan(json!({ "effective_media_file_id": null }));
        assert!(notice(&of_source, None).is_some());
        let unknown =
            plan(json!({ "effective_media_file_id": null, "source": { "height": 1080 } }));
        assert_eq!(notice(&unknown, None), None);
    }

    #[test]
    fn the_quality_that_was_chosen_has_its_own_words() {
        for (reason, words) in [
            (
                "quality_bandwidth_cap",
                "limited by the playback bandwidth cap.",
            ),
            (
                "quality_bandwidth_limit",
                "adjusted for the connection speed.",
            ),
            ("quality_fixed_rung", "using the selected playback quality."),
            (
                "quality_device_limit",
                "adjusted for this console's video limits.",
            ),
        ] {
            let plan = plan(json!({ "decision_reason": reason }));
            let small = claims((1920, 1080));
            let text = notice(&plan, Some(&small)).unwrap();
            assert_eq!(text, format!("Playing 1080p — {words}"));
        }
        let capped = plan(json!({ "degradation_warnings": [{ "code": "bandwidth_cap_applied" }] }));
        let text = notice(&capped, None).unwrap();
        assert_eq!(
            text,
            "Playing 1080p — limited by the playback bandwidth cap."
        );
    }

    #[test]
    fn nothing_that_the_server_words_freely_is_shown() {
        let plan = plan(
            json!({ "decision_reason": "private-value", "source": { "media_file_id": "played" },
            "degradation_warnings": [{ "code": "private-value" }] }),
        );
        let file = |id| file(id, "av1", "private-value".to_owned());
        let text = describe(
            &plan,
            Some("picked"),
            None,
            &[file("picked"), file("played")],
        );
        assert_eq!(
            text.unwrap(),
            "Playing another version instead of the one selected."
        );
    }

    #[test]
    fn equal_sizes_and_unlisted_files_are_told_too() {
        let files = [
            version("picked", "hevc", 1080),
            version("played", "hevc", 1080),
        ];
        let text = describe(&plan(json!({})), Some("picked"), None, &files);
        assert_eq!(
            text.unwrap(),
            "Playing another 1080p version instead of the one selected."
        );
        let text = describe(&plan(json!({})), Some("picked"), None, &[]);
        assert_eq!(
            text.unwrap(),
            "Playing 1080p instead of the selected version."
        );
    }

    #[test]
    fn a_converted_one_is_named_by_the_size_it_comes_in() {
        let plan = plan(
            json!({ "delivery": "server_transcode_hls", "effective_recipe": { "height": 720 } }),
        );
        assert!(notice(&plan, None).unwrap().starts_with("Playing 720p"));
    }
}
