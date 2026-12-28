//! Where a plan begins, the two clocks, and the plan's line in the log.

use bale_core::film_opening::StreamKind;
use bale_core::playback_plan::PlaybackPlan;
use serde_json::{Value, json};

use crate::player_flow::timeline::{
    Timeline, can_seek, describe, is_rewound, mount_player_start, mount_source_start,
    reopens_after_idle, start_place,
};

fn plan(plan: Value) -> PlaybackPlan {
    serde_json::from_value(plan).unwrap()
}

fn timeline(source_start: f64, player_start: f64, offset: f64) -> Timeline {
    Timeline {
        source_start,
        player_start,
        offset,
    }
}

#[test]
fn a_resumed_film_goes_back_seven_seconds_after_its_first_half_minute() {
    for (asked, stored, place, rewound) in [
        (None, Some(1_500.0), Some(1_493.0), true),
        (None, Some(30.0), Some(23.0), true),
        (None, Some(20.0), Some(20.0), false),
        (None, None, None, false),
        (None, Some(0.0), None, false),
        (None, Some(f64::NAN), None, false),
        (Some(0.0), Some(1_500.0), Some(0.0), false),
        // A place that isn't one falls back to the stored one.
        (Some(f64::NAN), Some(600.0), Some(593.0), false),
        (Some(-5.0), Some(600.0), Some(593.0), false),
    ] {
        let start = start_place(asked, stored, false);
        assert_eq!(start, place, "{asked:?} {stored:?}");
        assert_eq!(is_rewound(asked, stored, start), rewound);
    }
    assert_eq!(start_place(Some(600.0), None, true), Some(600.0));
}

#[test]
fn a_start_is_the_plans_unless_the_viewer_begins_anew() {
    let timeline = timeline(600.0, 10.0, 590.0);
    assert_eq!(timeline.start_of(Some(593.0), None), (10.0, 593.0));
    assert_eq!(timeline.start_of(None, None), (10.0, 600.0));
    assert_eq!(timeline.start_of(Some(0.0), Some(0.0)), (0.0, 0.0));
    // Another place that was asked for is in the plan already.
    assert_eq!(timeline.start_of(Some(600.0), Some(600.0)).0, 10.0);
    let bare = Timeline {
        player_start: 10.0,
        ..Timeline::default()
    };
    assert_eq!(bare.start_of(None, None), (10.0, 10.0));
}

#[test]
fn the_clocks_are_apart_by_the_plans_offset() {
    let later = timeline(120.0, 0.0, 120.0);
    assert_eq!(later.source_for(10.0), Some(130.0));
    assert_eq!(later.player_for(130.0), Some(10.0));
    assert_eq!(later.player_for(10.0), None);
    assert_eq!(timeline(0.0, 0.0, -120.0).source_for(10.0), None);
    for nowhere in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(later.source_for(nowhere), None);
        assert_eq!(later.player_for(nowhere), None);
    }
}

#[test]
fn a_plan_without_places_begins_at_zero() {
    assert_eq!(Timeline::of(&plan(json!({}))), Timeline::default());
    let odd = plan(
        json!({ "timeline": { "source_start_seconds": -1.0, "player_start_seconds": -2.0,
        "timeline_offset_seconds": -120.0 } }),
    );
    assert_eq!(Timeline::of(&odd), timeline(0.0, 0.0, -120.0));
    // JSON has no such numbers, but a sum can come to one.
    let mut odd = odd;
    let places = odd.timeline.as_mut().unwrap();
    places.player_start_seconds = Some(f64::NAN);
    places.timeline_offset_seconds = Some(f64::INFINITY);
    assert_eq!(Timeline::of(&odd), Timeline::default());
}

#[test]
fn the_log_has_every_id_of_a_plan_in_one_order() {
    let full = json!({ "delivery": "original_http", "decision_reason": "quality_device_limit",
        "requested_media_file_id": "202779", "effective_media_file_id": "24796", "active_quality": "1080p",
        "degradation_warnings": [{ "code": "quality_reduction_unavailable" }, { "code": "subtitle_track_unavailable" }],
        "transformations": [
            { "name": "server_dv7_to_hdr10", "executor": "server", "recipe_version": "2", "validated_claims": ["hdr10"] },
            { "name": "audio_to_aac" }] });
    assert_eq!(
        describe(&plan(full)),
        "plan delivery=original_http reason=quality_device_limit requested=202779 effective=24796 quality=1080p \
         warnings=quality_reduction_unavailable,subtitle_track_unavailable \
         transformations=server_dv7_to_hdr10,audio_to_aac"
    );
    assert_eq!(describe(&plan(json!({}))), "plan");
    let bare = json!({ "delivery": "server_transcode_hls", "decision_reason": " ", "requested_media_file_id": "7",
        "effective_media_file_id": "", "degradation_warnings": [],
        "transformations": [{ "executor": "server" }, { "name": "  " }] });
    assert_eq!(
        describe(&plan(bare)),
        "plan delivery=server_transcode_hls requested=7"
    );
    let codes: Vec<Value> = (1..=11)
        .map(|n| json!({ "code": format!("w{n}") }))
        .collect();
    assert_eq!(
        describe(&plan(json!({ "degradation_warnings": codes }))),
        "plan warnings=w1,w2,w3,w4,w5,w6,w7,w8,+3"
    );
}

#[test]
fn the_log_has_nothing_of_a_plan_but_its_ids() {
    for unsafe_value in [
        "https://example.invalid/video?st=secret",
        "Authorization: Bearer secret",
        "a=b",
        "two\nlines",
        "café",
    ] {
        let odd = json!({ "delivery": unsafe_value, "decision_reason": unsafe_value,
            "requested_media_file_id": unsafe_value, "effective_media_file_id": unsafe_value,
            "active_quality": unsafe_value,
            "degradation_warnings": [{ "code": unsafe_value }, { "code": "kept_code" }],
            "transformations": [{ "name": unsafe_value }] });
        assert_eq!(
            describe(&plan(odd)),
            "plan delivery=? reason=? requested=? effective=? quality=? warnings=?,kept_code transformations=?"
        );
    }
    let long = json!({ "delivery": "a".repeat(161) });
    assert_eq!(describe(&plan(long)), "plan delivery=?");
    let private = json!({ "delivery": "original_http", "plan_id": "plan-secret", "session_id": "session-secret",
        "plan_attempt_key": "key-secret", "source": { "container": "secret", "video_codec": "secret" },
        "stream": { "url": "https://example.invalid/video?st=secret", "protocol": "secret" },
        "transformations": [{ "name": "video_to_h264", "executor": "secret", "validated_claims": ["secret"] }] });
    assert_eq!(
        describe(&plan(private)),
        "plan delivery=original_http transformations=video_to_h264"
    );
}

fn progressive(source: f64, origin: f64) -> Value {
    json!({
        "delivery": "server_remux_progressive",
        "timeline": {
            "source_start_seconds": source,
            "player_start_seconds": (source - origin).max(0.0),
            "stream_origin_seconds": origin,
            "timeline_offset_seconds": origin,
            "seek_window_start_seconds": origin,
        },
        "source": { "duration_seconds": 1800.0 },
    })
}

#[test]
fn a_progressive_mount_opens_at_its_origin_and_counts_from_there() {
    for (asked, origin, player_start) in [(1_493.0, 1_488.0, 5.0), (0.0, 0.0, 0.0)] {
        let mut wire = progressive(asked, origin);
        let remux = plan(wire.clone());
        let clocks = Timeline::of(&remux);
        assert_eq!(clocks.start_of(None, None).0, player_start);
        assert_eq!(clocks.start_of(None, Some(0.0)).0, 0.0);
        assert_eq!(mount_player_start(&remux, player_start), 0.0);
        assert_eq!(mount_source_start(&remux, asked), origin);
        assert_eq!(clocks.source_for(12.0), Some(origin + 12.0));

        wire["delivery"] = json!("server_remux_hls");
        let hls = plan(wire);
        assert_eq!(mount_player_start(&hls, player_start), player_start);
        assert_eq!(mount_source_start(&hls, asked), asked);
    }
}

#[test]
fn no_seek_stays_inside_a_progressive_mount_whatever_window_its_plan_names() {
    let mut wire = progressive(600.0, 596.0);
    wire["timeline"]["can_seek_anywhere"] = json!(true);
    wire["timeline"]["seek_window_end_seconds"] = json!(1_800.0);
    let remux = plan(wire.clone());
    assert!(!can_seek(&remux, 700.0, StreamKind::File, true));
    assert!(!can_seek(&remux, 597.0, StreamKind::File, true));
    wire["delivery"] = json!("original_http");
    assert!(can_seek(&plan(wire), 700.0, StreamKind::File, true));
}

#[test]
fn only_a_progressive_film_paused_for_a_minute_is_opened_again() {
    for (delivery, paused_at, now, reopens) in [
        ("server_remux_progressive", Some(0), 59_999, false),
        ("server_remux_progressive", Some(0), 60_000, true),
        ("server_remux_progressive", None, 600_000, false),
        ("server_remux_hls", Some(0), 600_000, false),
    ] {
        let mut wire = progressive(120.0, 118.0);
        wire["delivery"] = json!(delivery);
        let reopened = reopens_after_idle(&plan(wire), paused_at, now);
        assert_eq!(reopened, reopens, "{delivery} {paused_at:?} {now}");
    }
}
