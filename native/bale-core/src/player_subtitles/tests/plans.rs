//! Plans as the server makes them.

use serde_json::{Value, json};

use crate::playback_plan::PlaybackPlan;

pub const SERVER: &str = "https://silo.example.com";
pub const ASS: &str = "/api/v2/stream/session/subtitles/3.ass?file_id=42";
pub const FONTS: &str = "/api/v2/stream/session/subtitles/3/fonts?file_id=42";
pub const SUP: &str = "/api/v2/stream/session/subtitles/1.sup";

pub fn on_server(path: &str) -> String {
    format!("{SERVER}{path}")
}

pub fn read(plan: Value) -> PlaybackPlan {
    serde_json::from_str(&plan.to_string()).unwrap()
}

/// A direct play whose subtitle decision is this.
pub fn with(subtitle: Value) -> PlaybackPlan {
    read(json!({ "delivery": "original_http", "subtitle": subtitle }))
}

/// An ASS file with its fonts.
pub fn ass() -> Value {
    json!({
        "mode": "render",
        "track_id": "file:42:subtitle:3",
        "artifact": {
            "url": ASS, "format": "ass", "mime_type": "text/x-ssa", "timing_origin_seconds": 0.0,
        },
        "inventory": [
            null,
            {
                "track_id": "file:42:subtitle:2",
                "font_bundle_url": "/api/v2/stream/session/subtitles/2/fonts?file_id=42",
            },
            { "track_id": "file:42:subtitle:3", "font_bundle_url": FONTS },
        ],
    })
}

/// `subtitle` with some of its fields changed, each by its JSON pointer.
pub fn changed(mut subtitle: Value, fields: &[(&str, Value)]) -> Value {
    for (field, value) in fields {
        *subtitle.pointer_mut(field).unwrap() = value.clone();
    }
    subtitle
}

/// Pictures in the film that the server has no file of.
pub fn embedded(mode: Value, stream: Value) -> Value {
    json!({
        "mode": mode,
        "track_id": "file:42:subtitle:1",
        "embedded": { "stream_index": stream },
    })
}

/// PGS pictures in the film, of which the server has a .sup file.
pub fn embedded_pgs() -> Value {
    let mut subtitle = embedded(json!("render"), json!(3));
    let other = "/api/v2/stream/session/subtitles/0.sup";
    subtitle["inventory"] = json!([
        { "track_id": "file:42:subtitle:0", "codec": "hdmv_pgs_subtitle", "url": other },
        { "track_id": "file:42:subtitle:1", "codec": "hdmv_pgs_subtitle", "url": SUP },
    ]);
    subtitle
}
