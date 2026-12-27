//! What a start asks the server for: a file with its tracks, and everything this console can do with it. Silo-android's
//! TvVideoPlaybackStarter.kt and PlaybackCapabilityDetector.kt, silo-apple's ApplePlaybackV3Capabilities.swift.

use serde::{Deserialize, Serialize};

use super::contract::*;
use super::features;
use crate::dolby_vision7;
use crate::dotnet::{eq_ignore_case, is_blank};
use crate::software_decode::{
    AUDIO_CODECS, DEMUXED_VIDEO_CODECS, FFMPEG_VIDEO_CODECS, PACKAGED_VIDEO_CODECS, VIDEO_CODECS,
};
use crate::tone_map;

/// Audio that FFmpeg's MP4 muxer takes. The server copies any codec that is claimed into MP4 without a check of its own
/// (candidate_video_v3.go `remuxAudioFacts`), so what isn't here is left to it to convert to AAC.
const MP4_AUDIO_CODECS: [&str; 7] = ["aac", "ac3", "eac3", "mp3", "flac", "opus", "alac"];

/// The server then answers a range past byte 0 of a progressive stream with 409 before the remux starts, instead of
/// sending the stream from its beginning (protocol_v3.go `FeatureProgressiveRangeRefusalV3`).
const RANGE_REFUSAL: &str = "progressive_range_refusal_v1";

/// The original's audio track is found by its place in the catalog, and checked before it plays.
pub const PICKED_AUDIO_CLAIM: &str = "client_selected_audio_track_v1";
/// Only the original maps its range onto the output.
pub const MANAGED_RANGE_CLAIM: &str = "client_managed_dynamic_range_v1";
/// A single-layer Dolby Vision profile 8 file plays through an ordinary HEVC decoder as its base layer. The server keeps
/// every other condition (capabilities_v3.go `clientDV8BaseLayerFallbackV3`).
pub const DOLBY_VISION8_CLAIM: &str = crate::software_decode::DOLBY_VISION8_BASE_LAYER_CLAIM;

/// The contract's limit for the model.
const MODEL_LENGTH: usize = 128;

/// Everything a start is made of.
#[derive(Clone, Deserialize)]
pub struct StartArguments {
    pub file_id: String,
    /// The console maps this file's range itself. Only known for a file of a title that was read.
    pub manages_dynamic_range: bool,
    pub profile_id: String,
    pub attempt_id: String,
    pub start_position: Option<f64>,
    /// An ordinal among the file's audio tracks; `None` leaves it to the server.
    pub audio_index: Option<i32>,
    /// A combined index, the external ones first; -1 is Off.
    pub subtitle_index: Option<i32>,
    pub device: Device,
    pub client: Client,
}

/// A start that can't be asked for: the caller's mistake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InvalidStart {
    NoFile,
    NoProfile,
    NoAttempt,
    Position,
    Audio,
    Subtitle,
    Channels,
    /// Only FFmpeg decodes in software.
    SoftwareDecoder,
}

pub fn start_body(arguments: StartArguments) -> Result<StartBody, InvalidStart> {
    check(&arguments)?;
    let manages_range = arguments.manages_dynamic_range;
    let device = arguments.device;
    let passthrough = AudioPassthrough {
        passthrough_codecs: device.audio_passthrough_codecs.clone(),
        max_channels: device.max_channels,
        entries: device.passthrough_entries.clone(),
        spatializer_enabled: false,
    };
    let context = PlaybackContext {
        form_factor: "tv".to_owned(),
        app_version: (arguments.client.client_version.clone()).unwrap_or("unknown".to_owned()),
        device: device_context(&arguments.client),
        output: Output {
            hdr_details: device.hdr.clone(),
            audio_passthrough: passthrough.clone(),
            current_sink: match device.audio_passthrough_codecs.is_empty() {
                true => "local_output".to_owned(),
                false => "passthrough_sink".to_owned(),
            },
            display: Display {
                hdr_evidence: device.display_hdr_evidence.clone(),
                hdr_types: device.hdr.clone(),
            },
        },
        deliveries: deliveries(&device, manages_range),
        protocol_version: PROTOCOL_VERSION,
        app_build: arguments.client.client_build,
        app_channel: arguments.client.client_channel,
    };
    let file_id = arguments.file_id;
    let track = |kind: &str, index: i32| format!("file:{file_id}:{kind}:{index}");
    // The server refuses a negative index, and takes a missing pair for Off.
    let subtitle = arguments.subtitle_index.filter(|index| *index >= 0);
    let audio = arguments.audio_index;
    Ok(StartBody {
        profile_id: arguments.profile_id,
        playback_attempt_id: arguments.attempt_id,
        client_features: features::of_start(&context, &device.video_decode),
        client_capabilities: Codecs {
            video_evidence: device.video_evidence,
            audio_evidence: device.audio_evidence,
            codecs_video: device.video_codecs,
            codecs_video_hardware: device.hardware_video_codecs,
            video_decode: device.video_decode,
            codecs_audio: device.audio_decode_codecs,
            containers: device.containers,
            hdr: tone_map::has_hdr_output(&device.hdr),
            hdr_details: device.hdr,
            audio_passthrough: passthrough,
        },
        client_playback_context: context,
        installation_id: None,
        protocol_version: PROTOCOL_VERSION,
        quality_preference: "auto".to_owned(),
        subtitle_fidelity_preference: "preserve".to_owned(),
        progress_persistence: "server".to_owned(),
        start_position: arguments.start_position,
        audio_track_id: audio.map(|index| track("audio", index)),
        audio_track_index: audio,
        subtitle_track_id: subtitle.map(|index| track("subtitle", index)),
        subtitle_track_index: subtitle,
        metered: false,
        bandwidth_cap_kbps: None,
        bandwidth_estimate_kbps: None,
        bandwidth_estimate_source: None,
        learned_limit: None,
        // That claim holds for this file alone.
        allow_alternate_versions: manages_range.then_some(false),
        file_id,
    })
}

fn check(arguments: &StartArguments) -> Result<(), InvalidStart> {
    let device = &arguments.device;
    let is_foreign = |decoder: &VideoDecoder| {
        !decoder.hardware && !FFMPEG_VIDEO_CODECS.contains(&decoder.codec.as_str())
    };
    let position = arguments.start_position;
    let checks = [
        (is_blank(Some(&arguments.file_id)), InvalidStart::NoFile),
        (
            is_blank(Some(&arguments.profile_id)),
            InvalidStart::NoProfile,
        ),
        (
            is_blank(Some(&arguments.attempt_id)),
            InvalidStart::NoAttempt,
        ),
        (
            position.is_some_and(|position| !position.is_finite() || position < 0.0),
            InvalidStart::Position,
        ),
        (
            arguments.audio_index.is_some_and(|index| index < 0),
            InvalidStart::Audio,
        ),
        (
            arguments.subtitle_index.is_some_and(|index| index < -1),
            InvalidStart::Subtitle,
        ),
        (device.max_channels < 1, InvalidStart::Channels),
        (
            device.video_decode.iter().any(is_foreign),
            InvalidStart::SoftwareDecoder,
        ),
    ];
    match checks.into_iter().find(|(is_wrong, _)| *is_wrong) {
        Some((_, invalid)) => Err(invalid),
        None => Ok(()),
    }
}

/// On Xbox the model is the product's name, never the name the owner gave the console. The server keeps it with its
/// route events for the administrator (playback_v3.go `ClientModel`). Elsewhere nothing is sent.
fn device_context(client: &Client) -> DeviceContext {
    let is_xbox = client.platform == "xbox";
    let model = client.device_model.as_deref().map(str::trim);
    let model = model.filter(|model| is_xbox && !model.is_empty());
    DeviceContext {
        platform: client.platform.clone(),
        manufacturer: is_xbox.then(|| "Microsoft".to_owned()),
        model: model.map(|model| model.chars().take(MODEL_LENGTH).collect()),
        platform_details: NoDetails {},
    }
}

fn deliveries(device: &Device, manages_range: bool) -> Deliveries {
    let original = original(device, manages_range);
    let packaged = SubtitleSupport {
        // The server reads subtitles in the container only for the original.
        native_embedded: Vec::new(),
        ..device.subtitles.clone()
    };
    Deliveries {
        progressive: progressive(device, &original, packaged.clone()),
        hls: hls(device, &original, packaged),
        original_http: original,
    }
}

/// The file as it is. Only here does the player find the catalog's audio track itself: a package has the one track that
/// the server chose.
fn original(device: &Device, manages_range: bool) -> Delivery {
    let is_supported = device.original_http_supported;
    let claims = [
        (
            device.original_audio_track_selection_supported,
            PICKED_AUDIO_CLAIM,
        ),
        (
            device.original_dolby_vision8_base_layer_supported,
            DOLBY_VISION8_CLAIM,
        ),
        (manages_range, MANAGED_RANGE_CLAIM),
    ];
    let claims = claims
        .into_iter()
        .filter(|(holds, _)| is_supported && *holds);
    let makes_hdr10 = is_supported && device.original_dolby_vision7_base_layer_supported;
    Delivery {
        enabled: is_supported,
        supported_on_device: is_supported,
        failure_reason: None,
        containers: device.containers.clone(),
        video_codecs: device.video_codecs.clone(),
        audio_decode_codecs: device.audio_decode_codecs.clone(),
        audio_passthrough_codecs: device.audio_passthrough_codecs.clone(),
        max_channels: device.max_channels,
        hdr_details: device.hdr.clone(),
        subtitles: SubtitleSupport {
            embedded_bitmap: false,
            ..device.subtitles.clone()
        },
        features: Vec::new(),
        transformations: makes_hdr10.then(dolby_vision7_recipe).into_iter().collect(),
        auth_header_refresh: false,
        validated_claims: claims.map(|(_, claim)| claim.to_owned()).collect(),
    }
}

fn dolby_vision7_recipe() -> Recipe {
    Recipe {
        name: dolby_vision7::RECIPE.to_owned(),
        executor: "client".to_owned(),
        recipe_version: dolby_vision7::RECIPE_VERSION.to_owned(),
        validated_claims: dolby_vision7::VALIDATED_CLAIMS.map(str::to_owned).to_vec(),
    }
}

/// One fragmented MP4 that only moves forward (candidate_routes_v3.go `progressiveCandidate`): FFmpeg reads it, and every
/// seek is a new plan. It takes only codecs that were checked in packages.
fn progressive(device: &Device, original: &Delivery, subtitles: SubtitleSupport) -> Delivery {
    let is_supported = device.progressive_supported;
    Delivery {
        enabled: is_supported,
        supported_on_device: is_supported,
        failure_reason: (!is_supported).then(|| "progressive_executor_unavailable".to_owned()),
        containers: vec!["mp4".to_owned()],
        video_codecs: only(&original.video_codecs, |codec| {
            PACKAGED_VIDEO_CODECS.contains(&codec)
        }),
        audio_decode_codecs: only(&original.audio_decode_codecs, |codec| {
            MP4_AUDIO_CODECS.contains(&codec)
        }),
        subtitles,
        features: is_supported
            .then(|| RANGE_REFUSAL.to_owned())
            .into_iter()
            .collect(),
        transformations: Vec::new(),
        validated_claims: Vec::new(),
        ..original.clone()
    }
}

/// Through FFmpeg HLS takes the original's codecs but AV1, which waits for the console's own decoder (owner, 2026-11-16).
/// Windows' own HLS has neither FFmpeg's decoders nor its demuxer.
fn hls(device: &Device, original: &Delivery, subtitles: SubtitleSupport) -> Delivery {
    let through_ffmpeg = device.hls_ffmpeg_supported;
    let takes = |codec: &str| match through_ffmpeg {
        true => !eq_ignore_case(Some(codec), "av1") && PACKAGED_VIDEO_CODECS.contains(&codec),
        false => !VIDEO_CODECS.contains(&codec) && !DEMUXED_VIDEO_CODECS.contains(&codec),
    };
    Delivery {
        enabled: device.hls_supported,
        supported_on_device: device.hls_supported,
        containers: vec!["m3u8".to_owned(), "hls".to_owned()],
        video_codecs: only(&original.video_codecs, takes),
        audio_decode_codecs: only(&original.audio_decode_codecs, |codec| {
            !AUDIO_CODECS.contains(&codec)
        }),
        subtitles,
        transformations: Vec::new(),
        validated_claims: Vec::new(),
        ..original.clone()
    }
}

fn only(codecs: &[String], keep: impl Fn(&str) -> bool) -> Vec<String> {
    let kept = codecs.iter().filter(|codec| keep(codec));
    kept.cloned().collect()
}
