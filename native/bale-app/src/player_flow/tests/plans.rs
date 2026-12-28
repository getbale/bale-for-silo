//! Titles, and what a pretended server answers.

use std::sync::Arc;

use bale_core::catalog::title::Title;
use bale_core::playback_plan::PlaybackDecision;
use bale_core::player_session::attempt::Asked;
use bale_core::title_choice::Launch;
use serde_json::{Value, json};

use crate::player_flow::request::PlayRequest;

pub const SERVER: &str = "https://silo.test";
pub const LENGTH: f64 = 3_600.0;

/// How the server gives the film.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delivery {
    #[default]
    Original,
    /// One MP4 response from the place on.
    Remux,
    /// Segments, whose window is the whole film.
    Hls,
}

/// A film with two audio tracks and two subtitles, which the viewer left at this second.
pub fn title(stored: Option<f64>) -> Arc<Title> {
    let answer = json!({ "content_id": "film", "type": "movie", "title": "Night Drive",
        "user_state": { "position_seconds": stored },
        "versions": [{ "file_id": "42", "resolution": "1080p",
            "audio_tracks": [
                { "language": "eng", "codec": "aac", "channels": 2 },
                { "language": "jpn", "codec": "ac3", "channels": 6 }],
            "subtitle_tracks": [
                { "index": 3, "language": "eng", "codec": "subrip" },
                { "index": 4, "language": "fre", "codec": "subrip" }] }] });
    let mut title = Title::read(answer.to_string().as_bytes(), SERVER).unwrap();
    title.playback_position_seconds = stored;
    Arc::new(title)
}

pub fn launch() -> Launch {
    Launch {
        file_id: Some("42".to_owned()),
        edition_id: None,
        audio_index: None,
        subtitle_index: None,
        starts_over: false,
    }
}

pub fn request() -> PlayRequest {
    PlayRequest::new(launch())
}

pub fn asked() -> Asked {
    Asked {
        file_id: "42".to_owned(),
        audio_track_id: None,
        audio_track_index: Some(0),
        subtitle_track_index: None,
        quality_preference: "original".to_owned(),
        has_hdr_output: false,
        video_decode: Vec::new(),
    }
}

/// What the next answers of the server look like.
#[derive(Clone, Debug)]
pub struct Offer {
    pub delivery: Delivery,
    pub session: String,
    pub can_reanchor: bool,
    /// Merged into the plan.
    pub plan: Value,
}

impl Default for Offer {
    fn default() -> Self {
        Self {
            delivery: Delivery::Original,
            session: "session-1".to_owned(),
            can_reanchor: true,
            plan: json!({}),
        }
    }
}

impl Offer {
    /// A plan for this second of the film.
    pub fn plan_at(&self, place: f64, audio: i32) -> PlaybackDecision {
        // A remux begins at the keyframe before its place.
        let (delivery, protocol, url, timeline) = match self.delivery {
            Delivery::Original => (
                "original_http",
                "http",
                "/api/v2/stream/session/film.mkv",
                json!({ "source_start_seconds": place, "player_start_seconds": place,
                    "timeline_offset_seconds": 0, "can_seek_anywhere": true }),
            ),
            Delivery::Remux => (
                "server_remux_progressive",
                "http",
                "/api/v2/stream/session/film.mp4",
                json!({ "source_start_seconds": place, "player_start_seconds": 0,
                    "timeline_offset_seconds": keyframe(place) }),
            ),
            Delivery::Hls => (
                "server_transcode_hls",
                "hls",
                "/api/v2/playback/transcode/session/master.m3u8",
                json!({ "source_start_seconds": place, "player_start_seconds": place,
                    "timeline_offset_seconds": 0, "seek_window_start_seconds": 0,
                    "seek_window_end_seconds": 1_800 }),
            ),
        };
        let mut plan = json!({ "plan_id": "plan", "delivery": delivery, "decision_reason": "fits",
            "effective_media_file_id": "42",
            "stream": { "url": url, "protocol": protocol },
            "source": { "media_file_id": "42", "duration_seconds": LENGTH, "bitrate_kbps": 8_000,
                "video_codec": "h264", "dynamic_range": "sdr" },
            "selected_tracks": { "audio": { "index": audio } },
            "timeline": timeline });
        merge(&mut plan, &self.plan);
        let features = if self.can_reanchor {
            json!(["seek_reanchor_v1", "playback_plan_summary_v1"])
        } else {
            json!([])
        };
        read(
            json!({ "outcome": "playable", "session_id": self.session, "playback_plan": plan,
            "server_features": features }),
        )
    }
}

pub fn keyframe(place: f64) -> f64 {
    (place / 4.0).floor() * 4.0
}

/// The server's own refusal.
pub fn unavailable(message: &str) -> Box<PlaybackDecision> {
    let terminal = json!({ "reason": "no_route", "message": message });
    Box::new(read(
        json!({ "outcome": "adaptation_unavailable", "session_id": "session-1",
        "terminal": terminal }),
    ))
}

fn read(decision: Value) -> PlaybackDecision {
    serde_json::from_value(decision).unwrap()
}

fn merge(into: &mut Value, other: &Value) {
    match (into, other) {
        (Value::Object(into), Value::Object(other)) => {
            for (key, value) in other {
                merge(into.entry(key).or_insert(Value::Null), value);
            }
        }
        (into, other) => *into = other.clone(),
    }
}
