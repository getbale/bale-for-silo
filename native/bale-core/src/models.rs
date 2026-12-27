//! A title's files as `catalog/wire/files.rs` reads them from the server's answer, and the JSON shapes that the C# side
//! sends: the plan as `playback_plan.rs` has it, and Bale's own records in snake_case. Only the fields that the logic
//! here reads are declared; serde ignores the rest. Never log these: plans carry stream URLs and headers, and files the
//! server's paths.

use serde::{Deserialize, Serialize};

pub use crate::playback_plan::{
    DegradationWarning, EffectiveRecipe, EmbeddedSubtitle, PlaybackPlan, PlaybackSource,
    SelectedTracks, StreamInfo, SubtitleDecision, SubtitleInventoryItem, TrackIdentity,
    Transformation, ValidationClaims, VideoClaims,
};

#[derive(Debug, Default, Clone)]
pub struct FileVersion {
    pub file_id: Option<String>,
    pub codec_audio: Option<String>,
    pub container: Option<String>,
    pub effective_audio_track_index: Option<i64>,
    pub codec_video: Option<String>,
    pub resolution: Option<String>,
    pub bitrate: Option<i64>,
    pub file_size: Option<i64>,
    pub hdr: Option<bool>,
    pub edition_key: Option<String>,
    pub edition_raw: Option<String>,
    pub presentation_kind: Option<String>,
    pub presentation_group_key: Option<String>,
    pub presentation_part_index: Option<i64>,
    pub presentation_part_total: Option<i64>,
    pub video_tracks: Option<Vec<VideoTrack>>,
    pub audio_tracks: Option<Vec<AudioTrack>>,
    pub subtitle_tracks: Option<Vec<VersionSubtitleTrack>>,
    pub chapters: Option<Vec<VersionChapter>>,
    pub intro: Option<Marker>,
    pub credits: Option<Marker>,
    pub recap: Option<Marker>,
    pub preview: Option<Marker>,
}

#[derive(Debug, Default, Clone)]
pub struct VersionChapter {
    pub start_seconds: Option<f64>,
    pub title: Option<String>,
    pub thumbnail_url: Option<String>,
}

/// Where a file's intro, credits, recap or preview runs, in seconds.
#[derive(Debug, Default, Clone)]
pub struct Marker {
    pub start: Option<f64>,
    pub end: Option<f64>,
}

/// The player also names the one that plays, by the three values it reads of it (`playback_stats.options_facts`).
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct AudioTrack {
    pub language: Option<String>,
    pub title: Option<String>,
    pub embedded_title: Option<String>,
    pub codec: Option<String>,
    pub layout: Option<String>,
    pub channels: Option<i64>,
    pub bitrate: Option<i64>,
    pub default: Option<bool>,
}

#[derive(Debug, Default, Clone)]
pub struct VersionSubtitleTrack {
    pub embedded_title: Option<String>,
    pub default: Option<bool>,
    pub language: Option<String>,
    pub title: Option<String>,
    pub codec: Option<String>,
    pub external: Option<bool>,
    pub forced: Option<bool>,
    pub hearing_impaired: Option<bool>,
    pub index: Option<i64>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct AudioTrackSignature {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embedded_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<i64>,
}

/// The body of PUT /api/v2/audio-prefs/{id}. What isn't known is left out, never null.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct AudioPreferenceUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_track_index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_signature: Option<AudioTrackSignature>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct SubtitleTrackSignature {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forced: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hearing_impaired: Option<bool>,
}

/// The body of PUT /api/v2/subtitle-prefs/{id}, likewise.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct SubtitlePreferenceUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_track_index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_signature: Option<SubtitleTrackSignature>,
}

/// The server's edition/part group (`PlaybackVariant`): only what edition grouping reads.
#[derive(Debug, Default, Clone)]
pub struct PlaybackVariant {
    pub edition_key: Option<String>,
    pub edition_raw: Option<String>,
    pub parts: Option<Vec<PlaybackVariantPart>>,
}

#[derive(Debug, Default, Clone)]
pub struct PlaybackVariantPart {
    pub part_index: Option<i64>,
    pub versions: Option<Vec<VariantFile>>,
}

/// One of the title's files, by its id: the server repeats the whole file here.
#[derive(Debug, Default, Clone)]
pub struct VariantFile {
    pub file_id: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct VideoTrack {
    pub codec: Option<String>,
    pub height: Option<i64>,
    pub width: Option<i64>,
    pub bitrate: Option<i64>,
    pub frame_rate: Option<String>,
    pub profile: Option<String>,
    pub dolby_vision: Option<String>,
    pub video_range: Option<String>,
    pub video_range_type: Option<String>,
    pub hdr10_plus: Option<bool>,
    pub bit_depth: Option<i64>,
    pub pixel_format: Option<String>,
    pub color_transfer: Option<String>,
    pub color_primaries: Option<String>,
    pub color_space: Option<String>,
    pub dv_profile: Option<i64>,
    pub dv_bl_present: Option<bool>,
    pub dv_config_present: Option<bool>,
    pub dv_el_present: Option<bool>,
    pub dv_bl_compat_id: Option<i64>,
    pub dv_bl_compat_id_present: Option<bool>,
}

/// Bale's `DeviceCapabilities` record, the fields the ported logic reads. Bale's own records have
/// no serde defaults: a field the C# side names differently is a loud error, not a silent false.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct DeviceCapabilities {
    pub video_codecs: Vec<String>,
    pub video_decode: Vec<DecodeClaim>,
    pub audio_decode_codecs: Vec<String>,
    pub containers: Vec<String>,
    pub hdr: HdrCapabilities,
    pub display_hdr_evidence: String,
    pub original_http_supported: bool,
    pub original_dolby_vision7_base_layer_supported: bool,
    pub original_dynamic_range_mapping_supported: bool,
    pub av1_dynamic_range_mapping_supported: bool,
    pub software_dynamic_range_mapping_supported: bool,
}

/// Bale's `VideoDecodeCapability`, complete (C# always writes every field).
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct DecodeClaim {
    pub codec: String,
    pub profiles: Vec<String>,
    pub bit_depths: Vec<i32>,
    pub max_width: Option<i32>,
    pub max_height: Option<i32>,
    #[serde(deserialize_with = "crate::dotnet::optional_double")]
    pub max_frame_rate: Option<f64>,
    pub max_bitrate_kbps: Option<i32>,
    pub hardware: bool,
}

impl From<&crate::player_session::contract::VideoDecoder> for DecodeClaim {
    fn from(decoder: &crate::player_session::contract::VideoDecoder) -> Self {
        Self {
            codec: decoder.codec.clone(),
            profiles: decoder.profiles.clone(),
            bit_depths: decoder.bit_depths.clone(),
            max_width: decoder.max_width,
            max_height: decoder.max_height,
            max_frame_rate: decoder.max_frame_rate,
            max_bitrate_kbps: decoder.max_bitrate_kbps,
            hardware: decoder.hardware,
        }
    }
}

/// The fields of a `VideoDecodeCapability` the capability filters read.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct VideoDecode {
    pub codec: String,
    pub hardware: bool,
    #[serde(default)]
    pub max_width: Option<i32>,
    #[serde(default)]
    pub max_height: Option<i32>,
}

#[derive(Debug, Default, Clone, PartialEq, Deserialize, Serialize)]
pub struct HdrCapabilities {
    pub hdr10: bool,
    pub hdr10_plus: bool,
    pub hlg: bool,
    pub dolby_vision_profiles: Vec<i32>,
}

/// Bale's `DisplayModeFacts`. Equality is the C# record's: doubles compare with `Equals`, so NaN
/// equals NaN.
#[derive(Debug, Default, Clone, Copy, Deserialize)]
pub struct DisplayMode {
    pub smpte2084: bool,
    pub metadata2086: bool,
    pub stereo: bool,
    pub width: u32,
    pub height: u32,
    #[serde(deserialize_with = "crate::dotnet::double")]
    pub refresh_rate: f64,
}

impl PartialEq for DisplayMode {
    fn eq(&self, other: &Self) -> bool {
        self.smpte2084 == other.smpte2084
            && self.metadata2086 == other.metadata2086
            && self.stereo == other.stereo
            && self.width == other.width
            && self.height == other.height
            && (self.refresh_rate == other.refresh_rate
                || self.refresh_rate.is_nan() && other.refresh_rate.is_nan())
    }
}

/// A result the C# wrapper turns into `InvalidDataException(message)`.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Checked<T> {
    Ok(T),
    InvalidData(String),
}

impl<T> From<Result<T, &str>> for Checked<T> {
    fn from(result: Result<T, &str>) -> Self {
        match result {
            Ok(value) => Checked::Ok(value),
            Err(message) => Checked::InvalidData(message.to_owned()),
        }
    }
}
