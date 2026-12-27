//! The Options shelf's Info facts line (ui-components.md §B.3 item 5): length, resolution,
//! route, codecs, audio and subtitles in names people know, each left out when unknown.

use super::labels::named_layout;
use super::plan_facts::plain_decision;
use crate::dotnet::{is_blank, lower, non_empty, upper};
use crate::models::{AudioTrack, PlaybackPlan};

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
fn video_codec_name(codec: Option<&str>) -> Option<String> {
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

fn audio_codec_name(codec: Option<&str>) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    /// The facts of a plan without a length, a subtitle or a track that is known to play.
    fn facts(plan: &Value) -> String {
        options_facts(&read(plan), None, None, None)
    }

    fn facts_with(plan: &Value, codec: &str, channels: i64) -> String {
        let playing = AudioTrack {
            codec: Some(codec.to_owned()),
            channels: Some(channels),
            ..AudioTrack::default()
        };
        options_facts(&read(plan), None, None, Some(&playing))
    }

    fn read(plan: &Value) -> PlaybackPlan {
        serde_json::from_value(plan.clone()).unwrap()
    }

    #[test]
    fn they_stand_in_their_order_and_what_is_unknown_is_left_out() {
        let plan = read(&json!({ "delivery": "original_http",
            "source": { "video_codec": "h264", "audio_codec": "ac3", "audio_channels": 6, "height": 2160 } }));
        let facts = |clock: Option<&str>, subtitles| {
            options_facts(&plan, clock.map(str::to_owned), subtitles, None)
        };
        let known = "4K · Direct play · H.264 · Dolby Digital · 5.1";
        assert_eq!(
            facts(Some("10:34"), Some("English")),
            format!("10:34 · {known} · English subtitles")
        );
        for none in [None, Some(""), Some("Off")] {
            assert_eq!(facts(None, none), known);
        }
        assert_eq!(options_facts(&read(&json!({})), None, None, None), "");
    }

    #[test]
    fn what_the_server_makes_counts_before_the_source() {
        let source = json!({ "video_codec": "hevc", "audio_codec": "eac3", "audio_channels": 6,
            "height": 2160, "dynamic_range": "hdr10" });
        assert_eq!(
            facts(&json!({ "delivery": "original_http", "source": source })),
            "4K · Direct play · HEVC · Dolby Digital Plus · 5.1"
        );
        let recipe = json!({ "video_codec": "h264", "audio_codec": "aac", "audio_channels": 2, "height": 1080 });
        assert_eq!(
            facts(
                &json!({ "delivery": "server_transcode_hls", "source": source, "effective_recipe": recipe })
            ),
            "1080p · Transcode · H.264 · Dolby Digital Plus · 5.1 → AAC · Stereo"
        );
    }

    #[test]
    fn the_track_that_plays_says_what_the_plan_leaves_out() {
        let plan = json!({ "delivery": "original_http", "source": { "video_codec": "h264" } });
        assert_eq!(facts(&plan), "Direct play · H.264");
        assert_eq!(
            facts_with(&plan, "aac", 2),
            "Direct play · H.264 · AAC · Stereo"
        );
        let remux = json!({ "delivery": "server_remux_hls", "source": { "video_codec": "hevc" },
            "effective_recipe": { "audio_codec": "eac3", "audio_channels": 6 } });
        assert_eq!(
            facts_with(&remux, "truehd", 8),
            "Remux · HEVC · Dolby TrueHD · 7.1 → Dolby Digital Plus · 5.1"
        );
        // Nothing changes for one that already is what the server makes.
        assert_eq!(
            facts_with(&remux, "eac3", 6),
            "Remux · HEVC · Dolby Digital Plus · 5.1"
        );
        // The recipe of a file that plays as it is still names the track it began with.
        let direct = json!({ "delivery": "original_http",
            "source": { "video_codec": "hevc", "audio_codec": "aac", "audio_channels": 2 },
            "effective_recipe": { "audio_codec": "aac", "audio_channels": 2 } });
        assert_eq!(
            facts_with(&direct, "ac3", 2),
            "Direct play · HEVC · Dolby Digital · Stereo"
        );
    }

    #[test]
    fn a_video_codec_has_its_short_name() {
        for (codec, name) in [
            (Some("avc1.640029"), Some("H.264")),
            (Some("video/hevc"), Some("HEVC")),
            (Some("dvhe.08.06"), Some("Dolby Vision")),
            (Some("av01.0.08M.10"), Some("AV1")),
            (Some("vc1"), Some("VC-1")),
            (None, None),
        ] {
            assert_eq!(video_codec_name(codec).as_deref(), name);
        }
    }
}
