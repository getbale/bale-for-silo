//! What a play asks of the server's newer abilities: the features a start names, those it adds after reading what the
//! server offers, and the fields for a connection that is too slow, which the server refuses without their feature
//! (buffering_quality_v1; silo-server `validateBufferingQualityV3`).

use serde::Deserialize;

use super::contract::{PlaybackContext, ReplanBody, StartBody, VideoDecoder};
use crate::buffering::{Mode, OBSERVED_REBUFFER_SOURCE};
use crate::reanchor;
use crate::software_decode::SOFTWARE_VIDEO_DECODE_FEATURE;

/// The server knows this play through its numbered samples, and counts the last one. Bale plays nothing without it.
pub const SEQUENCED_PROGRESS: &str = "sequenced_progress_v1";
pub const BUFFERING_QUALITY: &str = "buffering_quality_v1";
/// External SubRip comes as the file that is kept, not as the server's WebVTT.
pub const SUBRIP_SIDECAR: &str = "subrip_sidecar_v1";
/// Plan without the limit that the server learned for this device, and keep it.
pub const LEARNED_LIMIT_IGNORE: &str = "ignore";
/// The estimate is a speed test's.
const PROBE_SOURCE: &str = "probe";
/// The range the server takes a speed in.
const KBPS: std::ops::RangeInclusive<i32> = 100..=1_000_000;

/// These say what Bale understands of the protocol. Those of the last kinds depend on what it can do.
///
/// - `header_authenticated_media_v1`: the addresses of a plan carry no signed login; Bale sends its own with each request.
/// - `paused_timeout_v1`: a play that was paused for too long ends with words of its own (server_end.rs).
///
/// Renditions of subtitles in a playlist aren't asked for: Windows' player wouldn't draw them.
pub fn of_start(context: &PlaybackContext, decoders: &[VideoDecoder]) -> Vec<String> {
    let mut features = vec![
        "playback_plan_v3",
        "client_video_transformations_v1",
        "device_quirks_v1",
        reanchor::FEATURE,
        "direct_stream_resume_v1",
        "header_authenticated_media_v1",
        "paused_timeout_v1",
    ];
    let original = &context.deliveries.original_http;
    if !original.subtitles.native_embedded.is_empty() {
        features.push("embedded_subtitles_v1");
    }
    if !context.output.audio_passthrough.entries.is_empty() {
        features.push("layout_aware_passthrough");
    }
    // The server passes over decoders in software unless the client asks for them (capabilities_v3.go `videoEligibleV3`).
    if decoders.iter().any(|decoder| !decoder.hardware) {
        features.push(SOFTWARE_VIDEO_DECODE_FEATURE);
    }
    features.into_iter().map(str::to_owned).collect()
}

pub fn has(features: &[String], feature: &str) -> bool {
    features.iter().any(|named| named == feature)
}

/// What a start agreed on with the server beyond its own list. The new plans of its play name it too: the server takes
/// their list for the play's (playback_v3.go), so a feature that is left out would be given up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Negotiated {
    pub added: Vec<String>,
    /// The speed test's reading that the start sent, for its plan's summary.
    pub estimate_kbps: Option<i32>,
}

/// What the start knows of the connection.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Connection {
    /// The server takes estimates from this device, and its connection isn't metered.
    pub sends_estimates: bool,
    pub estimate_kbps: Option<i32>,
    pub limits: Limits,
}

/// How far a play keeps to the speed that the server holds the connection for.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Limits {
    pub mode: Mode,
    /// A debug play: no limit at all.
    pub ignored: bool,
}

/// `body` as it goes out.
pub fn negotiate_start(
    body: &StartBody,
    installation: &str,
    server: &[Option<String>],
    connection: Connection,
) -> (StartBody, Negotiated) {
    let offers = |feature: &str| server.iter().flatten().any(|offered| offered == feature);
    let own = &body.client_features;
    let deliveries = body.client_playback_context.deliveries.each();
    let draws_text = (deliveries.iter()).any(|delivery| delivery.subtitles.sidecar_text);
    let mut added = Vec::new();
    // The server keeps it for the whole play.
    if offers(SUBRIP_SIDECAR) && draws_text {
        added.push(SUBRIP_SIDECAR);
    }
    if connection.sends_estimates {
        added.push(BUFFERING_QUALITY);
    }
    added.retain(|feature| !has(own, feature));
    let estimate = connection.estimate_kbps;
    let estimate = estimate.filter(|_| connection.sends_estimates && !connection.limits.ignored);
    let negotiated = Negotiated {
        added: added.into_iter().map(str::to_owned).collect(),
        estimate_kbps: estimate,
    };
    let mut sent = body.clone();
    sent.client_features
        .extend(negotiated.added.iter().cloned());
    sent.installation_id = Some(installation.to_owned());
    sent.bandwidth_estimate_kbps = estimate;
    sent.bandwidth_estimate_source = estimate.map(|_| PROBE_SOURCE.to_owned());
    sent.learned_limit =
        learned_limit(&sent.client_features, connection.limits, sent.learned_limit);
    sent.client_playback_context.drop_inactive_recipes();
    (sent, negotiated)
}

/// `body` as it goes out for a play whose start agreed on `added`.
pub fn negotiate_replan(
    mut body: ReplanBody,
    installation: &str,
    added: &[String],
    limits: Limits,
) -> ReplanBody {
    let own = &body.client_features;
    let missing: Vec<_> = added
        .iter()
        .filter(|feature| !has(own, feature))
        .cloned()
        .collect();
    body.client_features.extend(missing);
    body.installation_id = Some(installation.to_owned());
    body.learned_limit = learned_limit(&body.client_features, limits, body.learned_limit);
    body.client_playback_context.drop_inactive_recipes();
    keep_valid_speeds(&mut body, limits);
    body
}

/// One field out of its range fails the whole request. A source needs its feature and an estimate, and what was observed
/// needs that source.
fn keep_valid_speeds(body: &mut ReplanBody, limits: Limits) {
    let in_range = |speed: &i32| KBPS.contains(speed);
    let estimate = body.bandwidth_estimate_kbps.filter(in_range);
    let estimate = estimate.filter(|_| !limits.ignored);
    let names_source = has(&body.client_features, BUFFERING_QUALITY) && estimate.is_some();
    let source = body.bandwidth_estimate_source.take();
    let source = source.filter(|source| names_source && source == OBSERVED_REBUFFER_SOURCE);
    let observed = body.observed_throughput_kbps.filter(in_range);
    body.observed_throughput_kbps = observed.filter(|_| source.is_some());
    body.bandwidth_estimate_kbps = estimate;
    body.bandwidth_estimate_source = source;
}

/// A profile that turned lowering off doesn't get a limit that was learned on this device for another. What the request
/// says itself (Restore quality clears the limit) comes first.
fn learned_limit(features: &[String], limits: Limits, asked: Option<String>) -> Option<String> {
    let ignore = Some(LEARNED_LIMIT_IGNORE.to_owned());
    if !has(features, BUFFERING_QUALITY) {
        None
    } else if limits.ignored {
        ignore
    } else {
        asked.or(ignore.filter(|_| limits.mode == Mode::Never))
    }
}
