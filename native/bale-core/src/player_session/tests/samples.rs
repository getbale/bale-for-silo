//! A console, a start and a plan for the tests of a session.

use serde_json::{Value, json};

use crate::playback_plan::PlaybackPlan;
use crate::player_session::contract::StartBody;
use crate::player_session::start_body::{StartArguments, start_body};

pub fn device() -> Value {
    let range =
        json!({ "hdr10": false, "hdr10_plus": false, "hlg": false, "dolby_vision_profiles": [] });
    let subtitles = json!({ "native_embedded": [], "embedded_text": false, "sidecar_text": true,
        "ass_styling": true, "embedded_bitmap": true, "sidecar_bitmap": false, "font_attachments": true });
    json!({
        "containers": ["mp4", "mkv"], "video_codecs": ["h264", "hevc"], "audio_decode_codecs": ["aac"],
        "audio_passthrough_codecs": [], "max_channels": 8, "hdr": range, "subtitles": subtitles,
        "video_evidence": "platform_attested", "audio_evidence": "platform_attested",
        "hardware_video_codecs": ["h264"], "video_decode": [], "passthrough_entries": [],
        "display_hdr_evidence": "unknown", "original_http_supported": true,
        "original_audio_track_selection_supported": true, "original_dolby_vision8_base_layer_supported": false,
        "original_dolby_vision7_base_layer_supported": false, "progressive_supported": true,
        "hls_supported": true, "hls_ffmpeg_supported": true,
    })
}

/// A start of file 42 from second 12, for the profile and the attempt that are named so.
pub fn start_arguments() -> Value {
    json!({
        "file_id": "42", "manages_dynamic_range": false, "profile_id": "profile-id",
        "attempt_id": "attempt-id", "start_position": 12.0, "audio_index": null, "subtitle_index": null,
        "device": device(),
        "client": { "platform": "Xbox", "client_version": "1.2", "client_build": null, "client_channel": null,
            "device_model": "Console" },
    })
}

pub fn start() -> StartBody {
    let arguments: StartArguments = serde_json::from_value(start_arguments()).unwrap();
    start_body(arguments).unwrap()
}

/// The original of file 42.
pub fn plan(id: &str) -> Value {
    json!({
        "plan_id": id, "plan_attempt_key": format!("key-of-{id}"), "delivery": "original_http",
        "effective_media_file_id": "42", "stream": { "url": "/stream/original", "protocol": "http_progressive" },
        "timeline": { "source_start_seconds": 0, "player_start_seconds": 0, "timeline_offset_seconds": 0 },
        "selected_tracks": { "audio": { "id": "picked-audio", "index": 1 } },
    })
}

pub fn read_plan(id: &str) -> PlaybackPlan {
    serde_json::from_value(plan(id)).unwrap()
}
