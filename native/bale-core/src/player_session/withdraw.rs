//! What a play no longer offers after something of it failed, so that the server doesn't plan the same again.

use serde::Deserialize;

use super::contract::{Display, StartBody};
use super::start_body::{DOLBY_VISION8_CLAIM, MANAGED_RANGE_CLAIM, PICKED_AUDIO_CLAIM};
use crate::dolby_vision7;
use crate::models::HdrCapabilities;
use crate::software_decode::{
    DEMUXED_VIDEO_CODECS, FFMPEG_ONLY_CONTAINERS, SOFTWARE_VIDEO_DECODE_FEATURE, VIDEO_CODECS,
    normalize_codec,
};

/// How the player played what failed (`PlaybackRouteDecision`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct FailedRoute {
    pub console_tone_map: bool,
    pub use_ffmpeg: bool,
    pub software_video: bool,
    pub software_audio: bool,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub dolby_vision_base_layer: bool,
}

/// A progressive stream that failed isn't offered again. HLS or the original replaces it.
pub fn progressive(body: &mut StartBody) {
    let delivery = &mut body.client_playback_context.deliveries.progressive;
    delivery.enabled = false;
    delivery.supported_on_device = false;
    delivery.failure_reason = Some("progressive_executor_failed".to_owned());
}

/// The console maps no range, and plays no base layer of Dolby Vision 7.
pub fn range_mapping(body: &mut StartBody) {
    for delivery in body.client_playback_context.deliveries.each_mut() {
        (delivery.validated_claims).retain(|claim| claim != MANAGED_RANGE_CLAIM);
        (delivery.transformations).retain(|recipe| recipe.name != dolby_vision7::RECIPE);
    }
}

/// The display takes no HDR after all, although it lists a mode for it.
pub fn hdr_output(body: &mut StartBody) {
    range_mapping(body);
    let none = HdrCapabilities::default();
    body.client_capabilities.hdr = false;
    body.client_capabilities.hdr_details = none.clone();
    let context = &mut body.client_playback_context;
    context.output.hdr_details = none.clone();
    context.output.display = Display {
        hdr_evidence: "unknown".to_owned(),
        hdr_types: none.clone(),
    };
    for delivery in context.deliveries.each_mut() {
        delivery.hdr_details = none.clone();
    }
}

/// The decoder can't take this audio, so another package of it wouldn't help: the server has to convert it.
pub fn audio_codec(body: &mut StartBody, codec: Option<&str>) {
    let failed = normalize_codec(codec);
    let keeps = |codec: &String| normalize_codec(Some(codec)) != failed;
    body.client_capabilities.codecs_audio.retain(keeps);
    for delivery in body.client_playback_context.deliveries.each_mut() {
        delivery.audio_decode_codecs.retain(keeps);
    }
}

/// The picked audio track wasn't found in the original. That says nothing of the video's decoder: the server packages the
/// same track.
pub fn original(body: &mut StartBody, reason: &str) {
    let delivery = &mut body.client_playback_context.deliveries.original_http;
    delivery.enabled = false;
    delivery.supported_on_device = false;
    delivery.failure_reason = Some(reason.to_owned());
    (delivery.validated_claims).retain(|claim| claim != PICKED_AUDIO_CLAIM);
}

/// FFmpeg failed: the server has to change what it decoded.
///
/// - Software video takes every software codec with it, and the file's own when that one usually has a decoder in hardware
///   (H.264, HEVC, VP9): the claims can't exclude the profiles that only software takes, so a remux of the same stream
///   would fail in the same way.
/// - A system decoder behind FFmpeg takes only a codec that Bale has through FFmpeg alone (VP9).
/// - A base layer that wouldn't open must not be offered again.
pub fn ffmpeg_route(body: &mut StartBody, route: &FailedRoute) {
    let failed = route.video_codec.as_deref();
    let keeps_video = |codec: &str| match route.software_video {
        true => !VIDEO_CODECS.contains(&codec) && failed != Some(codec),
        false => failed != Some(codec) || !DEMUXED_VIDEO_CODECS.contains(&codec),
    };
    // The claims have the server's exact names (pcm_s24le), the route has the usual one (pcm).
    let keeps_audio =
        |codec: &String| !route.software_audio || normalize_codec(Some(codec)) != route.audio_codec;
    let keeps_container =
        |container: &String| !FFMPEG_ONLY_CONTAINERS.contains(&container.as_str());
    let codecs = &mut body.client_capabilities;
    codecs.codecs_video.retain(|codec| keeps_video(codec));
    (codecs.codecs_video_hardware).retain(|codec| keeps_video(codec));
    (codecs.video_decode).retain(|decoder| {
        keeps_video(&decoder.codec) && (decoder.hardware || !route.software_video)
    });
    codecs.codecs_audio.retain(keeps_audio);
    codecs.containers.retain(keeps_container);
    for delivery in body.client_playback_context.deliveries.each_mut() {
        delivery.video_codecs.retain(|codec| keeps_video(codec));
        delivery.audio_decode_codecs.retain(keeps_audio);
        delivery.containers.retain(keeps_container);
        if route.dolby_vision_base_layer {
            (delivery.validated_claims).retain(|claim| claim != DOLBY_VISION8_CLAIM);
        }
    }
    if codecs.video_decode.iter().all(|decoder| decoder.hardware) {
        (body.client_features).retain(|feature| feature != SOFTWARE_VIDEO_DECODE_FEATURE);
    }
}
