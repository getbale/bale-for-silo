//! What an answer changes about the stream that plays, and what the play keeps of a plan it takes.

use super::contract::{StartBody, Tracks};
use super::replan_body::InvalidReplan;
use crate::playback_plan::{PlaybackPlan, SelectedTracks, TrackIdentity};

/// The first thing that a new plan changes about the stream, by a fixed name for the log. `None`: the player can go on
/// with it, and a subtitle pick changes only what is drawn over it (silo-android's InPlacePlanAdoption.kt
/// `mediaMountKey`). Subtitles that the server burns in are part of the video.
pub fn transport_change(playing: &PlaybackPlan, answer: &PlaybackPlan) -> Option<&'static str> {
    changed(playing, answer, false)
}

/// The same for the answer to a report that the player switched the audio itself. The stream plays the picked track
/// already, so the recipe's audio may differ. The subtitle must stay: nothing draws it anew.
pub fn audio_report_change(playing: &PlaybackPlan, answer: &PlaybackPlan) -> Option<&'static str> {
    let subtitle = |plan: &PlaybackPlan| {
        let shown = plan.subtitle.as_ref();
        let selected = plan.selected_tracks.as_ref();
        (
            shown.and_then(|subtitle| subtitle.mode.clone()),
            shown.and_then(|subtitle| subtitle.track_id.clone()),
            selected.and_then(|tracks| tracks.subtitle.as_ref()?.index),
        )
    };
    let is_other = subtitle(playing) != subtitle(answer);
    changed(playing, answer, true).or(is_other.then_some("subtitle"))
}

fn changed(
    playing: &PlaybackPlan,
    answer: &PlaybackPlan,
    audio_switched: bool,
) -> Option<&'static str> {
    let burns_in = |plan: &PlaybackPlan| {
        let subtitle = plan.subtitle.as_ref();
        subtitle.is_some_and(|subtitle| subtitle.mode.as_deref() == Some("burn_in"))
    };
    if burns_in(playing) || burns_in(answer) {
        return Some("burn_in");
    }
    if answer.delivery.is_none() || playing.delivery != answer.delivery {
        return Some("delivery");
    }
    let (Some(old), Some(new)) = (&playing.stream, &answer.stream) else {
        return Some("stream");
    };
    let Some(new_url) = new.url.as_deref().filter(|url| !url.is_empty()) else {
        return Some("stream");
    };
    let file = |plan: &PlaybackPlan| plan.source.as_ref()?.media_file_id.clone();
    let audio = |plan: &PlaybackPlan| plan.selected_tracks.as_ref()?.audio.as_ref()?.index;
    let checks = [
        (
            old.url.as_deref().map(stream_path) != Some(stream_path(new_url)),
            "stream.url",
        ),
        (old.protocol != new.protocol, "stream.protocol"),
        (old.container != new.container, "stream.container"),
        (old.mime_type != new.mime_type, "stream.mime_type"),
        (file(playing) != file(answer), "source.media_file_id"),
        (audio(playing) != audio(answer), "selected_tracks.audio"),
    ];
    let change = checks.into_iter().find(|(is_other, _)| *is_other);
    (change.map(|(_, name)| name))
        .or_else(|| recipe_change(playing, answer, audio_switched))
        .or_else(|| timeline_change(playing, answer))
}

fn recipe_change(
    playing: &PlaybackPlan,
    answer: &PlaybackPlan,
    audio_switched: bool,
) -> Option<&'static str> {
    let (old, new) = match (&playing.effective_recipe, &answer.effective_recipe) {
        (Some(old), Some(new)) => (old, new),
        (None, None) => return None,
        _ => return Some("effective_recipe"),
    };
    let is_other_video = old.video_codec != new.video_codec
        || (old.width, old.height) != (new.width, new.height)
        || old.dynamic_range != new.dynamic_range;
    let is_other_audio = old.audio_codec != new.audio_codec
        || old.audio_channels != new.audio_channels
        || old.audio_layout != new.audio_layout;
    if is_other_video {
        Some("effective_recipe.video")
    } else if is_other_audio && !audio_switched {
        Some("effective_recipe.audio")
    } else if old.bitrate_kbps != new.bitrate_kbps {
        Some("effective_recipe.bitrate")
    } else {
        None
    }
}

fn timeline_change(playing: &PlaybackPlan, answer: &PlaybackPlan) -> Option<&'static str> {
    let times = |plan: &PlaybackPlan| {
        let timeline = plan.timeline.as_ref();
        timeline.map_or((None, None), |timeline| {
            (
                timeline.stream_origin_seconds,
                timeline.timeline_offset_seconds,
            )
        })
    };
    let ((old_origin, old_offset), (origin, offset)) = (times(playing), times(answer));
    if old_origin != origin {
        Some("timeline.stream_origin")
    } else if old_offset != offset {
        Some("timeline.offset")
    } else {
        None
    }
}

/// The path names the stream. The server signs a new token into every plan's address: `?st=…`, and for a transcode
/// `…/st/<token>/…`.
fn stream_path(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let mut parts: Vec<_> = path.split('/').collect();
    let token = parts.iter().position(|part| *part == "st");
    if let Some(token) = token.and_then(|at| parts.get_mut(at + 1)) {
        *token = "";
    }
    parts.join("/")
}

/// The original has every audio track in it, so the player switches by itself. A package has only the track it was made
/// with (silo-android's AudioReconcile.kt `mountedAudioFor`).
pub fn switches_audio_itself(plan: &PlaybackPlan, audio: i32) -> bool {
    let selected = plan.selected_tracks.as_ref();
    let playing = selected.and_then(|tracks| tracks.audio.as_ref()?.index);
    audio >= 0
        && plan.delivery.as_deref() == Some("original_http")
        && playing != Some(i64::from(audio))
}

/// The player switched the audio itself: what comes later names the track that plays.
pub fn take_switched_audio(
    start: &mut StartBody,
    plan: &mut PlaybackPlan,
    audio: i32,
) -> Result<(), InvalidReplan> {
    if audio < 0 {
        return Err(InvalidReplan::Tracks);
    }
    let id = format!("file:{}:audio:{audio}", start.file_id);
    let tracks = plan
        .selected_tracks
        .get_or_insert_with(SelectedTracks::default);
    tracks.audio = Some(TrackIdentity {
        id: Some(id.clone()),
        index: Some(i64::from(audio)),
    });
    start.audio_track_id = Some(id);
    start.audio_track_index = Some(audio);
    Ok(())
}

/// A track change was taken: what comes later asks for its tracks.
pub fn take_tracks(start: &mut StartBody, tracks: &Tracks) {
    let (audio, subtitle) = (tracks.audio.as_ref(), tracks.subtitle.as_ref());
    start.audio_track_id = audio.map(|track| track.id.clone());
    start.audio_track_index = audio.and_then(|track| track.index);
    start.subtitle_track_id = subtitle.map(|track| track.id.clone());
    start.subtitle_track_index = subtitle.and_then(|track| track.index);
}
