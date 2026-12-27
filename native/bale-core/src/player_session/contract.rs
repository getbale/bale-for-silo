//! What a start and a new plan send to the server (playback protocol v3; silo-android's PlaybackProtocolV3.kt and
//! PlaybackModels.kt), field for field in the order the server's fixtures have, and what the player hands over about the
//! console. What isn't known is left out, never null.

use serde::{Deserialize, Serialize, Serializer};

use crate::models::HdrCapabilities;

pub const PROTOCOL_VERSION: i32 = 3;

/// A number of seconds or of frames as it has always been sent: a whole one without a fraction.
pub fn number<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    if value.fract() == 0.0 && value.abs() < EXACT {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
}

pub fn optional_number<S: Serializer>(
    value: &Option<f64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => number(value, serializer),
        None => serializer.serialize_none(),
    }
}

/// What the player knows of the console and its display (`DeviceCapabilities` in PlaybackCapabilities.cs).
#[derive(Clone, Debug, Deserialize)]
pub struct Device {
    pub containers: Vec<String>,
    pub video_codecs: Vec<String>,
    pub audio_decode_codecs: Vec<String>,
    pub audio_passthrough_codecs: Vec<String>,
    pub max_channels: i32,
    pub hdr: HdrCapabilities,
    pub subtitles: SubtitleSupport,
    pub video_evidence: String,
    pub audio_evidence: String,
    pub hardware_video_codecs: Vec<String>,
    pub video_decode: Vec<VideoDecoder>,
    pub passthrough_entries: Vec<PassthroughEntry>,
    pub display_hdr_evidence: String,
    pub original_http_supported: bool,
    pub original_audio_track_selection_supported: bool,
    pub original_dolby_vision8_base_layer_supported: bool,
    pub original_dolby_vision7_base_layer_supported: bool,
    pub progressive_supported: bool,
    pub hls_supported: bool,
    pub hls_ffmpeg_supported: bool,
}

/// The names Bale gives itself (`ClientIdentity`): the start sends its version and the console's model.
#[derive(Clone, Debug, Deserialize)]
pub struct Client {
    pub platform: String,
    pub client_version: Option<String>,
    pub client_build: Option<String>,
    pub client_channel: Option<String>,
    pub device_model: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VideoDecoder {
    pub codec: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decoder_name: Option<String>,
    pub profiles: Vec<String>,
    pub levels: Vec<i32>,
    pub bit_depths: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_width: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_height: Option<i32>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "optional_number"
    )]
    pub max_frame_rate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_bitrate_kbps: Option<i32>,
    pub hardware: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassthroughEntry {
    pub codec: String,
    pub channel_counts: Vec<i32>,
    pub layouts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioPassthrough {
    pub passthrough_codecs: Vec<String>,
    pub max_channels: i32,
    pub entries: Vec<PassthroughEntry>,
    pub spatializer_enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmbeddedSubtitles {
    pub container: String,
    pub codecs: Vec<String>,
    pub track_identity: String,
    pub ass_styling: bool,
    pub font_attachments: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SubtitleSupport {
    pub native_embedded: Vec<EmbeddedSubtitles>,
    pub embedded_text: bool,
    pub sidecar_text: bool,
    pub ass_styling: bool,
    pub embedded_bitmap: bool,
    pub sidecar_bitmap: bool,
    pub font_attachments: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Codecs {
    pub video_evidence: String,
    pub audio_evidence: String,
    pub codecs_video: Vec<String>,
    pub codecs_video_hardware: Vec<String>,
    pub video_decode: Vec<VideoDecoder>,
    pub codecs_audio: Vec<String>,
    pub containers: Vec<String>,
    pub hdr: bool,
    pub hdr_details: HdrCapabilities,
    pub audio_passthrough: AudioPassthrough,
}

/// An object the server wants that Bale has nothing for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NoDetails {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceContext {
    pub platform: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub platform_details: NoDetails,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Display {
    pub hdr_evidence: String,
    pub hdr_types: HdrCapabilities,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub hdr_details: HdrCapabilities,
    pub audio_passthrough: AudioPassthrough,
    pub current_sink: String,
    pub display: Display,
}

/// A change to the picture that either side can make.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    pub name: String,
    pub executor: String,
    pub recipe_version: String,
    pub validated_claims: Vec<String>,
}

impl Recipe {
    fn is_clients(&self) -> bool {
        self.executor.trim().eq_ignore_ascii_case("client")
    }
}

/// One way a file can reach the player.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    pub enabled: bool,
    pub supported_on_device: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
    pub containers: Vec<String>,
    pub video_codecs: Vec<String>,
    pub audio_decode_codecs: Vec<String>,
    pub audio_passthrough_codecs: Vec<String>,
    pub max_channels: i32,
    pub hdr_details: HdrCapabilities,
    pub subtitles: SubtitleSupport,
    pub features: Vec<String>,
    pub transformations: Vec<Recipe>,
    pub auth_header_refresh: bool,
    pub validated_claims: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deliveries {
    pub original_http: Delivery,
    pub progressive: Delivery,
    pub hls: Delivery,
}

impl Deliveries {
    pub fn each(&self) -> [&Delivery; 3] {
        [&self.original_http, &self.progressive, &self.hls]
    }

    pub fn each_mut(&mut self) -> [&mut Delivery; 3] {
        [
            &mut self.original_http,
            &mut self.progressive,
            &mut self.hls,
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaybackContext {
    pub form_factor: String,
    pub app_version: String,
    pub device: DeviceContext,
    pub output: Output,
    pub deliveries: Deliveries,
    pub protocol_version: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_build: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_channel: Option<String>,
}

impl PlaybackContext {
    /// The server refuses a whole request (422) in which a delivery that is off carries a client's recipe (protocol_v3.go,
    /// "client transformation capability is not enabled"). A failure and a debug mode turn deliveries off.
    pub fn drop_inactive_recipes(&mut self) {
        for delivery in self.deliveries.each_mut() {
            if !(delivery.enabled && delivery.supported_on_device) {
                (delivery.transformations).retain(|recipe| !recipe.is_clients());
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StartBody {
    pub file_id: String,
    pub profile_id: String,
    pub playback_attempt_id: String,
    pub client_features: Vec<String>,
    pub client_capabilities: Codecs,
    pub client_playback_context: PlaybackContext,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installation_id: Option<String>,
    pub protocol_version: i32,
    pub quality_preference: String,
    pub subtitle_fidelity_preference: String,
    pub progress_persistence: String,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "optional_number"
    )]
    pub start_position: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_track_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_track_index: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_track_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_track_index: Option<i32>,
    pub metered: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bandwidth_cap_kbps: Option<i32>,
    /// The highest current reading of the speed test; only a start sends it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bandwidth_estimate_kbps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bandwidth_estimate_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learned_limit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_alternate_versions: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<i32>,
}

/// No subtitle is Off.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tracks {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<Track>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<Track>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    pub classification: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decoder_name: Option<String>,
    /// The player's own evidence, which narrows what the new plan may use. The server isn't told.
    #[serde(default, skip_serializing)]
    pub audio_decoder_unsupported: bool,
}

impl Failure {
    pub fn new(classification: &str, message: &str) -> Self {
        Self {
            classification: classification.to_owned(),
            message: Some(message.to_owned()),
            decoder_name: None,
            audio_decoder_unsupported: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReplanBody {
    pub playback_attempt_id: String,
    pub replan_request_id: String,
    pub failed_plan_id: String,
    pub plan_attempt_id: String,
    pub plan_attempt_key: String,
    pub attempted_plan_keys: Vec<String>,
    pub attempt_count: i32,
    #[serde(serialize_with = "number")]
    pub position_seconds: f64,
    pub selected_tracks: Tracks,
    pub client_features: Vec<String>,
    pub client_capabilities: Codecs,
    pub client_playback_context: PlaybackContext,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installation_id: Option<String>,
    pub protocol_version: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operation: Option<String>,
    pub local_mutations: Vec<String>,
    pub quality_preference: String,
    pub metered: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bandwidth_cap_kbps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learned_limit: Option<String>,
    /// What a lowering plans under, or a later plan on Auto after it; never a speed test's reading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bandwidth_estimate_kbps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bandwidth_estimate_source: Option<String>,
    /// What arrived of the plan that kept buffering.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observed_throughput_kbps: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}
