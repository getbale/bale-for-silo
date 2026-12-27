//! Whether a seek's new plan keeps the same route, so that the seek may use it (silo-android's PlaybackSessionManager.kt,
//! `seekReanchorMismatch`). Plans carry stream grants: never log them.

use std::collections::HashSet;

use serde::Serialize;

use crate::playback_plan::{PlaybackDecision, PlaybackPlan, StreamInfo, SubtitleDecision};

pub const FEATURE: &str = "seek_reanchor_v1";

/// `answer` came to a seek of `session`, which plays `current` of the file that was asked for as `file`.
pub fn keeps_route(
    current: &PlaybackPlan,
    answer: &PlaybackDecision,
    session: &str,
    file: &str,
) -> bool {
    let mut features = answer.server_features.iter().flatten().flatten();
    let plan = answer.playback_plan.as_ref();
    let Some(next) = plan.filter(|_| answer.is_playable()) else {
        return false;
    };
    let names_session = |id: &Option<String>| id.as_deref() == Some(session);
    features.any(|feature| feature == FEATURE)
        && names_session(&answer.session_id)
        && (next.session_id.is_none() || names_session(&next.session_id))
        && has_same_files(current, next, file)
        && (&next.plan_id, &next.plan_attempt_key, &next.delivery)
            == (
                &current.plan_id,
                &current.plan_attempt_key,
                &current.delivery,
            )
        && stream(next) == stream(current)
        && subtitle(next) == subtitle(current)
        && next.subtitle_fidelity_policy == current.subtitle_fidelity_policy
        && is_same(&next.selected_tracks, &current.selected_tracks)
        && is_same(&next.effective_recipe, &current.effective_recipe)
        && is_same(&next.claims, &current.claims)
        && set(&next.transformations) == set(&current.transformations)
        && set(&next.applied_quirks) == set(&current.applied_quirks)
        && set(&next.runtime_corrections) == set(&current.runtime_corrections)
}

/// A file that a plan doesn't name is the one before it: what was asked for.
fn has_same_files(current: &PlaybackPlan, next: &PlaybackPlan, file: &str) -> bool {
    let files = |plan: &PlaybackPlan, asked: &str| {
        let requested = plan.requested_media_file_id.as_deref().unwrap_or(asked);
        let effective = plan.effective_media_file_id.as_deref();
        (
            requested.to_owned(),
            effective.unwrap_or(requested).to_owned(),
        )
    };
    let playing = files(current, file);
    files(next, &playing.0) == playing
}

/// The kind of stream. Its address and grants are other ones in each plan.
fn stream(plan: &PlaybackPlan) -> [Option<&str>; 4] {
    let stream = plan.stream.as_ref();
    let fields: [fn(&StreamInfo) -> &Option<String>; 4] = [
        |stream| &stream.protocol,
        |stream| &stream.mime_type,
        |stream| &stream.container,
        |stream| &stream.header_refresh,
    ];
    fields.map(|field| stream.and_then(|stream| field(stream).as_deref()))
}

/// How the subtitle comes, whatever its address.
fn subtitle(plan: &PlaybackPlan) -> [Option<String>; 5] {
    let part =
        |field: fn(&SubtitleDecision) -> Option<String>| plan.subtitle.as_ref().and_then(field);
    [
        part(|subtitle| subtitle.mode.clone()),
        part(|subtitle| subtitle.track_id.clone()),
        part(|subtitle| subtitle.artifact.as_ref()?.mime_type.clone()),
        part(|subtitle| subtitle.artifact.as_ref()?.format.clone()),
        part(|subtitle| subtitle.hls_rendition.as_ref().map(text)),
    ]
}

/// Every field of these types counts, one that is added later too.
fn text(part: &impl Serialize) -> String {
    serde_json::to_string(part).unwrap_or_default()
}

fn is_same<T: Serialize>(left: &Option<T>, right: &Option<T>) -> bool {
    left.as_ref().map(text) == right.as_ref().map(text)
}

/// The server's order means nothing, and none is the same as an empty list.
fn set<T: Serialize>(parts: &Option<Vec<T>>) -> HashSet<String> {
    parts.iter().flatten().map(text).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn plan() -> Value {
        json!({
            "plan_id": "plan", "plan_attempt_key": "route", "session_id": "session", "delivery": "server_transcode_hls",
            "requested_media_file_id": "file", "effective_media_file_id": "file",
            "stream": { "protocol": "hls", "mime_type": "application/vnd.apple.mpegurl", "container": "ts",
                "header_refresh": "auto", "url": "/first" },
            "effective_recipe": { "video_codec": "h264", "audio_codec": "aac", "dynamic_range": "sdr", "height": 1080 },
            "selected_tracks": { "audio": { "id": "audio", "index": 0 } },
            "claims": { "video": { "hdr10": true } },
            "subtitle": { "mode": "render", "track_id": "t1", "artifact": { "mime_type": "text/x-ssa", "format": "ass",
                "url": "/first.ass" }, "hls_rendition": { "name": "English" } },
            "subtitle_fidelity_policy": "preserve",
            "transformations": [{ "name": "a", "executor": "client" }, { "name": "b", "executor": "client" }],
            "applied_quirks": [{ "id": "q" }],
            "runtime_corrections": ["x", "y"],
        })
    }

    fn decision(plan: Value) -> Value {
        json!({ "outcome": "playable", "session_id": "session", "playback_plan": plan,
            "server_features": ["other", FEATURE] })
    }

    fn keeps(current: Value, answer: Value) -> bool {
        let current = serde_json::from_value(current).unwrap();
        let answer = serde_json::from_value(answer).unwrap();
        keeps_route(&current, &answer, "session", "file")
    }

    /// `plan()` with one field set, by its path.
    fn with(path: &str, value: Value) -> Value {
        let mut plan = plan();
        let mut part = &mut plan;
        for name in path.split('.') {
            part = &mut part[name];
        }
        *part = value;
        plan
    }

    #[test]
    fn addresses_and_times_may_change() {
        let mut next = with("stream.url", json!("/rotated"));
        next["subtitle"]["artifact"]["url"] = json!("/rotated.ass");
        next["timeline"] = json!({ "source_start_seconds": 80.0, "timeline_offset_seconds": 80.0 });
        next["source"] = json!({ "bitrate_kbps": 1 });
        next["active_quality"] = json!("720p");
        assert!(keeps(plan(), decision(next)));
    }

    #[test]
    fn anything_that_makes_the_route_may_not() {
        let other = json!("other");
        for (path, value) in [
            ("plan_id", other.clone()),
            ("plan_attempt_key", other.clone()),
            ("plan_attempt_key", Value::Null),
            ("session_id", other.clone()),
            ("requested_media_file_id", other.clone()),
            ("effective_media_file_id", other.clone()),
            ("delivery", json!("original_http")),
            ("stream.protocol", other.clone()),
            ("stream.mime_type", other.clone()),
            ("stream.container", other.clone()),
            ("stream.header_refresh", Value::Null),
            ("stream", Value::Null),
            ("effective_recipe.video_codec", json!("hevc")),
            ("effective_recipe.height", json!(720)),
            ("effective_recipe", Value::Null),
            ("selected_tracks.audio.index", json!(2)),
            ("selected_tracks", Value::Null),
            ("claims.video.hdr10", json!(false)),
            ("claims", Value::Null),
            ("subtitle.mode", json!("off")),
            ("subtitle.track_id", Value::Null),
            ("subtitle.artifact.mime_type", other.clone()),
            ("subtitle.artifact.format", json!("srt")),
            ("subtitle.artifact", Value::Null),
            ("subtitle.hls_rendition.name", other.clone()),
            ("subtitle", Value::Null),
            ("subtitle_fidelity_policy", Value::Null),
            (
                "transformations",
                json!([{ "name": "a", "executor": "client" }]),
            ),
            ("applied_quirks", Value::Null),
            ("runtime_corrections", json!(["x"])),
        ] {
            assert!(
                !keeps(plan(), decision(with(path, value.clone()))),
                "{path} {value}"
            );
        }
    }

    #[test]
    fn a_list_is_the_same_in_another_order_or_empty() {
        let mut next = plan();
        next["transformations"].as_array_mut().unwrap().reverse();
        next["runtime_corrections"] = json!(["y", "x", "x"]);
        assert!(keeps(plan(), decision(next)));
        for (one, other) in [(json!([]), Value::Null), (Value::Null, json!([]))] {
            let current = with("runtime_corrections", one);
            assert!(keeps(current, decision(with("runtime_corrections", other))));
        }
    }

    #[test]
    fn a_file_that_is_not_named_is_the_one_that_was_asked_for() {
        let mut nameless = with("requested_media_file_id", Value::Null);
        nameless["effective_media_file_id"] = Value::Null;
        assert!(keeps(nameless.clone(), decision(plan())));
        assert!(keeps(plan(), decision(nameless.clone())));
        let another = with("effective_media_file_id", json!("other"));
        assert!(!keeps(nameless.clone(), decision(another.clone())));
        // It names no version, where another than the asked one plays.
        assert!(!keeps(another, decision(nameless)));
    }

    #[test]
    fn a_plan_without_a_session_is_the_answers() {
        assert!(keeps(plan(), decision(with("session_id", Value::Null))));
        let mut other = decision(plan());
        other["session_id"] = json!("other");
        assert!(!keeps(plan(), other));
    }

    #[test]
    fn a_server_that_does_not_reanchor_or_play_keeps_nothing() {
        for (field, value) in [
            ("server_features", json!(["other"])),
            ("server_features", Value::Null),
            ("outcome", json!("adaptation_unavailable")),
            ("outcome", Value::Null),
            ("session_id", Value::Null),
            ("playback_plan", Value::Null),
        ] {
            let mut answer = decision(plan());
            answer[field] = value.clone();
            assert!(!keeps(plan(), answer), "{field} {value}");
        }
    }
}
