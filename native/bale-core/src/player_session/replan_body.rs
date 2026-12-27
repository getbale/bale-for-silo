//! What a play asks for when it goes on with another plan (silo-android's PlaybackSessionManager.kt): after a failure, at
//! another place, with other tracks, or in another quality.

use serde::{Deserialize, Serialize};

use super::contract::{Failure, PROTOCOL_VERSION, ReplanBody, StartBody, Track, Tracks};
use super::features::LEARNED_LIMIT_IGNORE;
use super::withdraw::{self, FailedRoute};
use crate::dolby_vision7;
use crate::dotnet::{eq_ignore_case, is_blank};
use crate::home_layout::new_id;
use crate::playback_plan::{PlaybackPlan, TrackIdentity};

/// The delivery that is one stream without ranges (`PlaybackProgressive`).
pub const PROGRESSIVE: &str = "server_remux_progressive";
/// The picked audio track couldn't be found or decoded in the original.
const AUDIO_SELECTION: &str = "audio_track_selection_failed";
/// The subtitle in the container couldn't be opened (protocol_v3.go `FailureSubtitleEmbeddedFailedV3`).
const EMBEDDED_SUBTITLE: &str = "subtitle_embedded_failed";
/// Nothing played within the time a start has.
const START_BUDGET: &str = "noPlayableTrackWithinBudget";
/// A stream gave up after its outage.
const TRANSPORT_STALL: &str = "transport_stall";
/// A seek never landed, in FFmpeg's or in Windows' pipeline.
const STUCK_SEEK: [&str; 2] = ["softwarePipelineFailed", "nativeItemFailed"];
const STUCK_SEEK_MESSAGE: &str = "Playback source could not reposition.";

/// The server's limit for a position: a year.
const LAST_POSITION: f64 = 31_536_000.0;

/// The play as it is when it asks.
pub struct Playing<'a> {
    pub start: &'a StartBody,
    pub plan: &'a PlaybackPlan,
    pub plan_attempt_id: &'a str,
    /// The keys of the plans that failed before.
    pub attempted_keys: &'a [String],
    /// The plans that were opened, from one; not the failures.
    pub count: i32,
    pub position: f64,
}

/// A new plan that can't be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InvalidReplan {
    /// The plan that plays has no id or no key.
    NoIdentity,
    Count,
    Position,
    Tracks,
}

/// What the quality controller decided (`BufferingQualityReplan`).
#[derive(Clone, Debug, Deserialize)]
pub struct QualityStep {
    pub operation: String,
    pub quality_preference: String,
    pub bandwidth_estimate_kbps: Option<i32>,
    pub bandwidth_estimate_source: Option<String>,
    pub learned_limit: Option<String>,
    pub observed_throughput_kbps: Option<i32>,
}

type Body = Result<ReplanBody, InvalidReplan>;

/// Something of the play failed. `route` is how it was played, if that is known.
pub fn after_failure(playing: &Playing, failure: Failure, route: Option<&FailedRoute>) -> Body {
    let mut start = playing.start.clone();
    let kind = failure.classification.as_str();
    // Only the subtitle failed, so what plays stays offered as it is. The server itself gives up subtitles from the
    // container for the rest of the play (playback-protocol-v3.md, "A confirmed native selection failure").
    if kind == EMBEDDED_SUBTITLE {
        return recovery(playing, start, failure);
    }
    // Seeks and reconnects don't come through here.
    if eq_ignore_case(playing.plan.delivery.as_deref(), PROGRESSIVE) {
        withdraw::progressive(&mut start);
    }
    // These say nothing of a decoder, the tone map or a track: a source that is slow or hangs fails in the same way. The
    // server leaves out the route that failed by its key (silo-apple b9446d5d).
    let is_stuck_seek = failure.message.as_deref() == Some(STUCK_SEEK_MESSAGE)
        && STUCK_SEEK[0] == kind
        || STUCK_SEEK[1] == kind;
    if is_stuck_seek || [START_BUDGET, TRANSPORT_STALL].contains(&kind) {
        return recovery(playing, start, failure);
    }
    let is_audio_selection = kind == AUDIO_SELECTION;
    if dolby_vision7::requires_base_layer(playing.plan) {
        withdraw::range_mapping(&mut start);
        if !is_audio_selection {
            let message = "DV7 base-layer playback failed; server conversion required.";
            return recovery(playing, start, Failure::new("player_failure", message));
        }
    }
    // A tone map that fails is no evidence against the video's or the audio's codec.
    if !is_audio_selection && route.is_some_and(|route| route.console_tone_map) {
        return after_tone_map_failure(playing, start);
    }
    if is_audio_selection {
        if failure.audio_decoder_unsupported {
            let played = route.and_then(|route| route.audio_codec.as_deref());
            let source = playing.plan.source.as_ref();
            let codec = played.or(source.and_then(|source| source.audio_codec.as_deref()));
            withdraw::audio_codec(&mut start, codec);
        }
        withdraw::original(&mut start, AUDIO_SELECTION);
        return recovery(playing, start, failure);
    }
    let Some(route) = route.filter(|route| route.use_ffmpeg) else {
        return recovery(playing, start, failure);
    };
    withdraw::ffmpeg_route(&mut start, route);
    let what = failure.message.as_deref().unwrap_or_default();
    let message = format!("FFmpegInteropX failed; server transcode required. {what}");
    let failure = Failure {
        decoder_name: Some("FFmpegInteropX".to_owned()),
        ..Failure::new("decoder_failure", &message)
    };
    recovery(playing, start, failure)
}

pub(super) fn after_tone_map_failure(playing: &Playing, mut start: StartBody) -> Body {
    withdraw::range_mapping(&mut start);
    let message = "Console tone mapping failed; server tone mapping required.";
    recovery(playing, start, Failure::new("player_failure", message))
}

/// The display didn't switch to HDR, so the server has to map the range.
pub fn after_hdr_output_failure(playing: &Playing) -> Body {
    let mut start = playing.start.clone();
    withdraw::hdr_output(&mut start);
    let message = "HDR output switch failed; server tone mapping required.";
    recovery(playing, start, Failure::new("player_failure", message))
}

/// The plan that plays joins those that failed.
fn recovery(playing: &Playing, start: StartBody, failure: Failure) -> Body {
    let key = playing.plan.plan_attempt_key.clone();
    let failed = [playing.attempted_keys, &[key.unwrap_or_default()]].concat();
    let mut body = body(playing, start, &failed, "failure_recovery", None)?;
    body.failure = Some(failure);
    Ok(body)
}

/// The same route from another place. It costs none of the recoveries, and holds nothing against the plan that plays.
pub fn for_seek(playing: &Playing) -> Body {
    check_count(playing)?;
    if !(0.0..=LAST_POSITION).contains(&playing.position) {
        return Err(InvalidReplan::Position);
    }
    unfailed(playing, "seek_reanchor", None)
}

/// The viewer picked a track: the same play from where it is. `None` keeps what plays, and -1 turns subtitles off. The
/// places are the catalog's, as in a start.
pub fn for_tracks(playing: &Playing, audio: Option<i32>, subtitle: Option<i32>) -> Body {
    check_count(playing)?;
    if audio.is_some_and(|index| index < 0) || subtitle.is_some_and(|index| index < -1) {
        return Err(InvalidReplan::Tracks);
    }
    let start = playing.start;
    let picked = |kind: &str, index: i32| Track {
        id: format!("file:{}:{kind}:{index}", start.file_id),
        index: Some(index),
    };
    let kept = tracks(start, playing.plan)?;
    let tracks = Tracks {
        audio: audio.map_or(kept.audio, |index| Some(picked("audio", index))),
        subtitle: match subtitle {
            None => kept.subtitle,
            Some(index) => (index >= 0).then(|| picked("subtitle", index)),
        },
    };
    unfailed(playing, "track_change", Some(tracks))
}

/// Another quality for the same play. Nothing failed.
pub fn for_quality(playing: &Playing, step: &QualityStep) -> Body {
    check_count(playing)?;
    let mut body = unfailed(playing, &step.operation, None)?;
    body.quality_preference = step.quality_preference.clone();
    body.bandwidth_estimate_kbps = step.bandwidth_estimate_kbps;
    body.bandwidth_estimate_source = step.bandwidth_estimate_source.clone();
    body.observed_throughput_kbps = step.observed_throughput_kbps;
    body.learned_limit = step.learned_limit.clone();
    Ok(body)
}

/// A new plan after a lowering keeps the lower quality. The estimate goes without its source: the server isn't to learn
/// from it again.
pub fn keep_lowered(body: &mut ReplanBody, step: &QualityStep) {
    body.quality_preference = step.quality_preference.clone();
    body.bandwidth_estimate_kbps = step.bandwidth_estimate_kbps;
    body.bandwidth_estimate_source = None;
    body.observed_throughput_kbps = None;
}

/// The player already switched the audio itself, and only says so. No limit applies, since the file plays at its rate
/// already: without this the server would plan Auto by what it holds the connection for, and its answer is taken.
pub fn only_report(body: &mut ReplanBody) {
    body.bandwidth_estimate_kbps = None;
    body.bandwidth_estimate_source = None;
    body.observed_throughput_kbps = None;
    body.learned_limit = Some(LEARNED_LIMIT_IGNORE.to_owned());
}

/// The server takes one to eight.
fn check_count(playing: &Playing) -> Result<(), InvalidReplan> {
    match playing.count {
        1..=8 => Ok(()),
        _ => Err(InvalidReplan::Count),
    }
}

fn unfailed(playing: &Playing, operation: &str, picked: Option<Tracks>) -> Body {
    let start = playing.start.clone();
    body(playing, start, playing.attempted_keys, operation, picked)
}

fn body(
    playing: &Playing,
    start: StartBody,
    attempted_keys: &[String],
    operation: &str,
    picked: Option<Tracks>,
) -> Body {
    let plan = playing.plan;
    let named = |name: &Option<String>| name.clone().filter(|name| !is_blank(Some(name)));
    let (Some(plan_id), Some(key)) = (named(&plan.plan_id), named(&plan.plan_attempt_key)) else {
        return Err(InvalidReplan::NoIdentity);
    };
    let mut attempted = Vec::<String>::new();
    for key in attempted_keys {
        if !is_blank(Some(key)) && !attempted.contains(key) {
            attempted.push(key.clone());
        }
    }
    let selected_tracks = match picked {
        Some(tracks) => tracks,
        None => tracks(&start, plan)?,
    };
    let position = playing.position;
    Ok(ReplanBody {
        playback_attempt_id: start.playback_attempt_id,
        replan_request_id: new_id(),
        failed_plan_id: plan_id,
        plan_attempt_id: playing.plan_attempt_id.to_owned(),
        plan_attempt_key: key,
        attempted_plan_keys: attempted,
        attempt_count: playing.count,
        position_seconds: match position.is_finite() && position > 0.0 {
            true => position,
            false => 0.0,
        },
        selected_tracks,
        client_features: start.client_features,
        client_capabilities: start.client_capabilities,
        client_playback_context: start.client_playback_context,
        installation_id: None,
        protocol_version: PROTOCOL_VERSION,
        operation: Some(operation.to_owned()),
        local_mutations: Vec::new(),
        quality_preference: start.quality_preference,
        metered: start.metered,
        bandwidth_cap_kbps: start.bandwidth_cap_kbps,
        learned_limit: None,
        bandwidth_estimate_kbps: None,
        bandwidth_estimate_source: None,
        observed_throughput_kbps: None,
        failure: None,
    })
}

/// What plays, or what the start asked for where the plan doesn't say.
fn tracks(start: &StartBody, plan: &PlaybackPlan) -> Result<Tracks, InvalidReplan> {
    let selected = plan.selected_tracks.as_ref();
    let audio = track(
        selected.and_then(|tracks| tracks.audio.as_ref()),
        start.audio_track_id.as_ref(),
        start.audio_track_index,
    )?;
    let subtitle = track(
        selected.and_then(|tracks| tracks.subtitle.as_ref()),
        start.subtitle_track_id.as_ref(),
        start.subtitle_track_index,
    )?;
    let is_off = |track: &Track| track.index.is_some_and(|index| index < 0);
    Ok(Tracks {
        audio,
        subtitle: subtitle.filter(|track| !is_off(track)),
    })
}

fn track(
    selected: Option<&TrackIdentity>,
    asked_id: Option<&String>,
    asked_index: Option<i32>,
) -> Result<Option<Track>, InvalidReplan> {
    let id = selected.and_then(|track| track.id.as_ref()).or(asked_id);
    let Some(id) = id.filter(|id| !is_blank(Some(id))) else {
        return Ok(None);
    };
    let index = match selected.and_then(|track| track.index) {
        Some(index) => Some(i32::try_from(index).map_err(|_| InvalidReplan::Tracks)?),
        None => asked_index,
    };
    Ok(Some(Track {
        id: id.clone(),
        index,
    }))
}

/// What the server is told of a failure that Windows' player reports: its code, and nothing that could name the media.
pub fn classify(hresult: Option<i32>, is_decoder: bool, is_network: bool) -> Failure {
    let kind = match (is_decoder, is_network) {
        (true, _) => "decoder_failure",
        (false, true) => "http_failure",
        (false, false) => "player_failure",
    };
    let message = match hresult {
        Some(code) => format!("MediaFailed 0x{code:08X}"),
        None => "MediaFailed".to_owned(),
    };
    Failure::new(kind, &message)
}
