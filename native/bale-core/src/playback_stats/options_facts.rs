//! The Options shelf's Info facts line (`PlaybackOptionsInfo.Facts`; ui-components.md §B.3 item 5): length, resolution,
//! route, codecs, audio and subtitles in names people know, each left out when unknown.

use serde::Deserialize;

use super::labels::named_layout;
use super::plan_facts::plain_decision;
use crate::dotnet::{is_blank, lower, non_empty, upper};
use crate::models::{AudioTrack, PlaybackPlan};

#[derive(Deserialize)]
pub struct OptionsFactsArgs {
    plan: PlaybackPlan,
    /// The length as a clock, when it is known.
    clock: Option<String>,
    subtitles: Option<String>,
    /// The catalog track that plays. A plan for a non-default track can leave its source audio fields out.
    playing_audio: Option<AudioTrack>,
}

pub fn options_facts_args(args: &OptionsFactsArgs) -> String {
    let subtitles = args.subtitles.as_deref();
    options_facts(
        &args.plan,
        args.clock.clone(),
        subtitles,
        args.playing_audio.as_ref(),
    )
}

/// `clock`: the length, when it is known. `playing_audio`: the catalog's track that plays.
pub fn options_facts(
    plan: &PlaybackPlan,
    clock: Option<String>,
    subtitles: Option<&str>,
    playing_audio: Option<&AudioTrack>,
) -> String {
    let (recipe, source) = (plan.effective_recipe.as_ref(), plan.source.as_ref());
    let height = recipe
        .and_then(|r| r.height)
        .or(source.and_then(|s| s.height));
    let video = recipe
        .and_then(|recipe| recipe.video_codec.as_deref())
        .or(source.and_then(|source| source.video_codec.as_deref()));
    let subtitles = non_empty(subtitles).filter(|&name| name != "Off");
    let parts = [
        clock,
        resolution_name(height),
        plain_decision(plan),
        video_codec_name(video),
        audio_value(plan, playing_audio),
        subtitles.map(|name| format!("{name} subtitles")),
    ];
    let known = parts.into_iter().flatten();
    let shown: Vec<String> = known.filter(|part| !is_blank(Some(part))).collect();
    shown.join(" · ")
}

/// What the audio is: "Dolby Digital · 5.1"; when the server converts it, "Dolby TrueHD · 7.1 → AAC · Stereo", so a remux
/// that re-encodes only the audio still shows.
fn audio_value(plan: &PlaybackPlan, playing: Option<&AudioTrack>) -> Option<String> {
    let planned = plan.source.as_ref();
    let source_codec = audio_codec_name(playing.and_then(|track| track.codec.as_deref()))
        .or_else(|| audio_codec_name(planned.and_then(|source| source.audio_codec.as_deref())));
    let channels = playing
        .and_then(|track| track.channels.filter(|&channels| channels > 0))
        .or(planned.and_then(|source| source.audio_channels));
    let source = describe_audio(source_codec.as_deref(), channels);
    // Direct play converts nothing; its recipe names the planned track, which a local switch has left.
    let direct = matches!(
        plan.delivery.as_deref(),
        Some("original_http" | "progressive")
    );
    let recipe = plan.effective_recipe.as_ref().filter(|_| !direct);
    let Some(output_codec) = audio_codec_name(recipe.and_then(|r| r.audio_codec.as_deref())) else {
        return source;
    };
    let output = describe_audio(Some(&output_codec), recipe.and_then(|r| r.audio_channels));
    if source_codec.as_ref() == Some(&output_codec) {
        return source;
    }
    match (source, output) {
        (Some(source), Some(output)) => Some(format!("{source} → {output}")),
        (_, output) => output,
    }
}

fn describe_audio(codec: Option<&str>, channels: Option<i64>) -> Option<String> {
    let layout = named_layout(channels, "ch");
    let parts: Vec<&str> = codec.into_iter().chain(layout.as_deref()).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// TvPlayerHud.kt videoCodecShortName: "H.264" rather than "avc1.640029".
pub fn video_codec_name(codec: Option<&str>) -> Option<String> {
    let id = lower(non_empty(codec)?);
    let id = id.rsplit('/').next().unwrap_or_default();
    let named = |prefixes: &[&str], ids: &[&str]| {
        prefixes.iter().any(|prefix| id.starts_with(prefix)) || ids.contains(&id)
    };
    let name = if named(&["avc"], &["h264"]) {
        "H.264"
    } else if named(&["hev", "hvc"], &["h265"]) {
        "HEVC"
    } else if named(&["dvh", "dva"], &[]) {
        "Dolby Vision"
    } else if named(&["av01"], &["av1"]) {
        "AV1"
    } else if named(&["vp09"], &["vp9"]) {
        "VP9"
    } else if named(&["vp08"], &["vp8"]) {
        "VP8"
    } else if named(&["mp4v"], &["mpeg4"]) {
        "MPEG-4"
    } else if named(&[], &["mpeg2", "mpeg2video"]) {
        "MPEG-2"
    } else if id == "vc1" {
        "VC-1"
    } else {
        return Some(upper(id.split('.').next().unwrap_or_default()));
    };
    Some(name.to_owned())
}

pub fn audio_codec_name(codec: Option<&str>) -> Option<String> {
    let id = lower(non_empty(codec)?);
    let name = match id.as_str() {
        "eac3" | "ec-3" => "Dolby Digital Plus",
        "ac3" | "ac-3" => "Dolby Digital",
        "truehd" => "Dolby TrueHD",
        "dts" | "dca" => "DTS",
        "aac" | "mp4a" => "AAC",
        "flac" => "FLAC",
        "opus" => "Opus",
        "mp3" => "MP3",
        "vorbis" => "Vorbis",
        _ if id.starts_with("pcm") => "PCM",
        _ => return Some(upper(&id)),
    };
    Some(name.to_owned())
}

fn resolution_name(height: Option<i64>) -> Option<String> {
    let height = height.filter(|&height| height > 0)?;
    Some(match height {
        2000.. => "4K".to_owned(),
        1000.. => "1080p".to_owned(),
        700.. => "720p".to_owned(),
        _ => format!("{height}p"),
    })
}
