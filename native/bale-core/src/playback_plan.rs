//! What the server decides about a play, and the plan in it (silo-server protocol_v3.go; in C#: PlaybackPlan.cs).
//!
//! The plan goes both ways as one type: `playback.start` and `playback.replan` read it from the server's answer for C#,
//! and C# hands it back to the functions that decide how to play it. It has only what C# or one of those functions reads.
//! A plan holds stream addresses and grants, so nothing here has a `Debug`: never log them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::answer::{Field, field};
use crate::dotnet::{is_blank, optional_double};

/// Objects of the server's answer, in which every field can be missing. An odd one is read as the generated client reads
/// it (api/answer.rs): a field of another type is missing, and anything but an object is one without fields.
macro_rules! server_objects {
    ($($(#[$about:meta])* $name:ident { $($(#[$attribute:meta])* $field:ident: $kind:ty,)* })*) => {$(
        $(#[$about])*
        #[derive(Default, Clone, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $name {
            $($(#[$attribute])* pub $field: Option<$kind>,)*
        }

        impl Field for $name {
            fn of(value: &Value) -> Option<Self> {
                Some(Self { $($field: field(value, stringify!($field)),)* })
            }
        }
    )*};
}

server_objects! {
    /// The answer to a start or a replan: a plan, or the reason why there is none.
    PlaybackDecision {
        outcome: String,
        session_id: String,
        playback_plan: PlaybackPlan,
        terminal: Terminal,
        server_features: Vec<Option<String>>,
    }

    Terminal {
        reason: String,
        message: String,
        retryable: bool,
    }

    PlaybackPlan {
        session_id: String,
        plan_id: String,
        plan_attempt_key: String,
        requested_media_file_id: String,
        effective_media_file_id: String,
        delivery: String,
        decision_reason: String,
        stream: StreamInfo,
        timeline: Timeline,
        source: PlaybackSource,
        effective_recipe: EffectiveRecipe,
        selected_tracks: SelectedTracks,
        subtitle: SubtitleDecision,
        subtitle_fidelity_policy: String,
        claims: ValidationClaims,
        transformations: Vec<Transformation>,
        applied_quirks: Vec<AppliedQuirk>,
        runtime_corrections: Vec<Option<String>>,
        degradation_warnings: Vec<DegradationWarning>,
        available_qualities: Vec<AvailableQuality>,
        active_quality: String,
    }

    StreamInfo {
        url: String,
        protocol: String,
        container: String,
        mime_type: String,
        /// Only for the requests C# makes: it sends them along with the plan, but no function here takes them.
        #[serde(skip_deserializing)]
        headers: BTreeMap<String, String>,
        header_refresh: String,
    }

    /// Positions in seconds, of the title and in the stream that plays it.
    Timeline {
        #[serde(deserialize_with = "optional_double")]
        source_start_seconds: f64,
        #[serde(deserialize_with = "optional_double")]
        stream_origin_seconds: f64,
        #[serde(deserialize_with = "optional_double")]
        player_start_seconds: f64,
        #[serde(deserialize_with = "optional_double")]
        timeline_offset_seconds: f64,
        #[serde(deserialize_with = "optional_double")]
        seek_window_start_seconds: f64,
        #[serde(deserialize_with = "optional_double")]
        seek_window_end_seconds: f64,
        can_seek_anywhere: bool,
    }

    /// The file the plan plays from.
    PlaybackSource {
        media_file_id: String,
        container: String,
        #[serde(deserialize_with = "optional_double")]
        duration_seconds: f64,
        bitrate_kbps: i64,
        video_codec: String,
        /// ffprobe's profile name ("high 10", "main 4:2:2 10", "profile 1"), lower-cased by the server.
        video_profile: String,
        video_level: i64,
        width: i64,
        height: i64,
        #[serde(deserialize_with = "optional_double")]
        frame_rate: f64,
        bit_depth: i64,
        dynamic_range: String,
        hdr10_plus: bool,
        dolby_vision_profile: i64,
        dv_bl_compat_id: i64,
        audio_codec: String,
        audio_channels: i64,
        audio_layout: String,
    }

    /// What the plan makes of the source.
    EffectiveRecipe {
        segment_container: String,
        bitrate_kbps: i64,
        video_codec: String,
        video_sample_entry: String,
        width: i64,
        height: i64,
        #[serde(deserialize_with = "optional_double")]
        frame_rate: f64,
        dynamic_range: String,
        audio_codec: String,
        audio_channels: i64,
        audio_layout: String,
    }

    SelectedTracks {
        audio: TrackIdentity,
        subtitle: TrackIdentity,
    }

    TrackIdentity {
        id: String,
        index: i64,
    }

    SubtitleDecision {
        mode: String,
        track_id: String,
        artifact: SubtitleArtifact,
        embedded: EmbeddedSubtitle,
        hls_rendition: HlsSubtitleRendition,
        /// C# may hand back an entry that is null.
        inventory: Vec<Option<SubtitleInventoryItem>>,
    }

    /// A subtitle file beside the stream.
    SubtitleArtifact {
        url: String,
        mime_type: String,
        format: String,
        #[serde(deserialize_with = "optional_double")]
        timing_origin_seconds: f64,
    }

    EmbeddedSubtitle {
        stream_index: i64,
    }

    HlsSubtitleRendition {
        group_id: String,
        name: String,
        index: i64,
        format: String,
        mime_type: String,
    }

    /// A subtitle track the file has, whether it plays or not.
    SubtitleInventoryItem {
        source: String,
        stream_index: i64,
        combined_index: i64,
        track_id: String,
        language: String,
        codec: String,
        forced: bool,
        default: bool,
        delivery: String,
        url: String,
        font_bundle_url: String,
    }

    /// What the server promises about the stream.
    ValidationClaims {
        video: VideoClaims,
        audio: AudioClaims,
        subtitles: SubtitleClaims,
    }

    VideoClaims {
        hdr10: bool,
        hdr10_plus: bool,
        hlg: bool,
        dolby_vision: bool,
        dolby_vision_reason: String,
    }

    AudioClaims {
        codec: String,
        passthrough: bool,
        atmos_preserved: bool,
        dts_variant: String,
        reason: String,
    }

    SubtitleClaims {
        bitmap_overlay: bool,
        bitmap_sidecar: bool,
        ass_styling_preserved: bool,
        reason: String,
    }

    Transformation {
        name: String,
        executor: String,
        recipe_version: String,
        validated_claims: Vec<Option<String>>,
    }

    /// A rule of the server's for this kind of device that shaped the plan.
    AppliedQuirk {
        id: String,
        action: String,
        reason: String,
        registry_revision: String,
    }

    DegradationWarning {
        code: String,
    }

    AvailableQuality {
        label: String,
        bitrate_kbps: i64,
    }
}

impl PlaybackDecision {
    pub fn is_playable(&self) -> bool {
        self.outcome.as_deref() == Some("playable")
            && !is_blank(self.session_id.as_deref())
            && self.playback_plan.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A decision with every field.
    fn decision() -> Value {
        json!({
            "outcome": "playback",
            "session_id": "s",
            "terminal": { "reason": "r", "message": "m", "retryable": true },
            "server_features": ["seek_reanchor_v1", null],
            "playback_plan": {
                "session_id": "s", "plan_id": "p", "plan_attempt_key": "k", "requested_media_file_id": "7",
                "effective_media_file_id": "8", "delivery": "original_http", "decision_reason": "direct_play",
                "stream": { "url": "/stream?grant=g", "protocol": "http", "container": "mkv", "mime_type": "video/x-matroska",
                    "headers": { "X-Grant": "g" }, "header_refresh": "none" },
                "timeline": { "source_start_seconds": 1.5, "stream_origin_seconds": 0.0, "player_start_seconds": 2.0,
                    "timeline_offset_seconds": -0.25, "seek_window_start_seconds": 3.0, "seek_window_end_seconds": 1e3,
                    "can_seek_anywhere": true },
                "source": { "media_file_id": "8", "container": "mkv", "duration_seconds": 5400.123, "bitrate_kbps": 60000,
                    "video_codec": "hevc", "video_profile": "main 10", "video_level": 153, "width": 3840, "height": 2160,
                    "frame_rate": 23.976, "bit_depth": 10, "dynamic_range": "hdr10", "hdr10_plus": false,
                    "dolby_vision_profile": 8, "dv_bl_compat_id": 1, "audio_codec": "truehd", "audio_channels": 8,
                    "audio_layout": "7.1" },
                "effective_recipe": { "segment_container": "fmp4", "bitrate_kbps": 60000, "video_codec": "hevc",
                    "video_sample_entry": "hvc1", "width": 3840, "height": 2160, "frame_rate": 24.0,
                    "dynamic_range": "hdr10", "audio_codec": "eac3", "audio_channels": 6, "audio_layout": "5.1" },
                "selected_tracks": { "audio": { "id": "a", "index": 1 }, "subtitle": { "id": "t", "index": -1 } },
                "subtitle": { "mode": "sidecar", "track_id": "t",
                    "artifact": { "url": "/t.vtt", "mime_type": "text/vtt", "format": "vtt", "timing_origin_seconds": 0.5 },
                    "embedded": { "stream_index": 3 },
                    "hls_rendition": { "group_id": "subs", "name": "English", "index": 0, "format": "vtt", "mime_type": "text/vtt" },
                    "inventory": [{ "source": "embedded", "stream_index": 3, "combined_index": 0, "track_id": "t",
                        "language": "eng", "codec": "subrip", "forced": false, "default": true, "delivery": "sidecar",
                        "url": "/t.srt", "font_bundle_url": "/fonts" }] },
                "subtitle_fidelity_policy": "preserve",
                "claims": {
                    "video": { "hdr10": true, "hdr10_plus": false, "hlg": false, "dolby_vision": false, "dolby_vision_reason": "v" },
                    "audio": { "codec": "truehd", "passthrough": false, "atmos_preserved": true, "dts_variant": "ma", "reason": "a" },
                    "subtitles": { "bitmap_overlay": true, "bitmap_sidecar": false, "ass_styling_preserved": true, "reason": "s" } },
                "transformations": [{ "name": "n", "executor": "client", "recipe_version": "1", "validated_claims": ["c", null] }],
                "applied_quirks": [{ "id": "q", "action": "x", "reason": "y", "registry_revision": "9" }],
                "runtime_corrections": ["c"],
                "degradation_warnings": [{ "code": "w" }],
                "available_qualities": [{ "label": "1080p", "bitrate_kbps": 8000 }],
                "active_quality": "1080p",
            },
        })
    }

    fn read(value: &Value) -> Value {
        serde_json::to_value(PlaybackDecision::of(value)).unwrap()
    }

    /// The names of all fields of `value`, with those of the objects in it.
    fn fields(value: &Value, path: &str, found: &mut Vec<String>) {
        match value {
            Value::Object(object) => {
                for (name, value) in object {
                    let path = format!("{path}/{name}");
                    found.push(path.clone());
                    fields(value, &path, found);
                }
            }
            Value::Array(entries) => {
                for (index, entry) in entries.iter().enumerate() {
                    fields(entry, &format!("{path}/{index}"), found);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn a_decision_keeps_every_field_bale_reads_and_no_other() {
        let whole = decision();
        assert_eq!(read(&whole), whole);
        let mut more = whole.clone();
        more["protocol_version"] = json!(3);
        more["playback_plan"]["expires_at"] = json!("soon");
        more["playback_plan"]["stream"]["header_refresh_url"] = json!("/again");
        assert_eq!(read(&more), whole);
    }

    /// As `BaleCoreArgs.Server` writes it, but for the headers.
    #[test]
    fn a_plan_comes_back_from_csharp_whole() {
        let mut plan = decision()["playback_plan"].take();
        let back: PlaybackPlan = serde_json::from_value(plan.clone()).ok().unwrap();
        plan["stream"]["headers"] = Value::Null;
        assert_eq!(serde_json::to_value(back).unwrap(), plan);

        // C# leaves out what is null, and writes what is no number as a name.
        let json = r#"{ "source": { "frame_rate": "NaN", "duration_seconds": 5 }, "timeline": {}, "other": [1],
            "subtitle": { "inventory": [null, {}] } }"#;
        let plan: PlaybackPlan = serde_json::from_str(json).ok().unwrap();
        let source = plan.source.unwrap();
        assert!(source.frame_rate.unwrap().is_nan());
        assert_eq!(source.duration_seconds, Some(5.0));
        assert_eq!(plan.timeline.unwrap().source_start_seconds, None);
        let inventory = plan.subtitle.unwrap().inventory.unwrap();
        assert_eq!(
            inventory.iter().map(Option::is_some).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn an_odd_field_costs_only_itself() {
        let whole = decision();
        let mut paths = Vec::new();
        fields(&whole, "", &mut paths);
        for path in paths {
            for odd in [
                json!(null),
                json!([[]]),
                json!("odd"),
                json!(true),
                json!(0.5),
            ] {
                let mut decision = whole.clone();
                *decision.pointer_mut(&path).unwrap() = odd.clone();
                let mut read = read(&decision);
                // What became of the field itself depends on its type; the rest is as if it had been right.
                if let Some(field) = read.pointer_mut(&path) {
                    *field = whole.pointer(&path).unwrap().clone();
                }
                if path != "/playback_plan/stream/headers/X-Grant" {
                    assert_eq!(read, whole, "{path} {odd}");
                }
            }
        }
        let odd = json!({
            "terminal": "t", "server_features": 7,
            "playback_plan": {
                "stream": { "url": 5, "headers": { "a": "b", "c": 1, "d": null } }, "source": [],
                "applied_quirks": [{ "id": "q" }, null, "x"], "degradation_warnings": {},
                "runtime_corrections": ["r", 1], "subtitle": { "inventory": [7] },
                "effective_recipe": { "width": 1.5, "height": "2", "frame_rate": 24 },
            },
        });
        let decision = PlaybackDecision::of(&odd).unwrap();
        assert!(decision.terminal.unwrap().message.is_none());
        assert_eq!(decision.server_features, Some(Vec::new()));
        let plan = decision.playback_plan.unwrap();
        let stream = plan.stream.unwrap();
        assert_eq!(stream.url, None);
        assert_eq!(
            serde_json::to_value(&stream.headers).unwrap(),
            json!({ "a": "b" })
        );
        assert!(plan.source.unwrap().container.is_none());
        let quirks = plan.applied_quirks.unwrap();
        let ids: Vec<_> = quirks.iter().map(|quirk| quirk.id.as_deref()).collect();
        assert_eq!(ids, [Some("q"), None, None]);
        assert_eq!(plan.degradation_warnings.unwrap().len(), 0);
        assert_eq!(
            plan.runtime_corrections,
            Some(vec![Some("r".to_owned()), None])
        );
        let inventory = plan.subtitle.unwrap().inventory.unwrap();
        assert!(matches!(&inventory[..], [Some(item)] if item.track_id.is_none()));
        let recipe = plan.effective_recipe.unwrap();
        assert_eq!(
            (recipe.width, recipe.height, recipe.frame_rate),
            (None, None, Some(24.0))
        );
    }
}
