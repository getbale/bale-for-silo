//! The names and number formats of single stats values.

use super::metadata_id;
use crate::dotnet::{format_fixed, lower, non_empty, round_half_away, upper};

/// Apple's video codec names ("HEVC", "H.264", "AV1"...). A codec it does not name shows in capitals.
pub fn video_codec(codec: Option<&str>) -> Option<String> {
    let id = lower(non_empty(codec)?);
    Some(match id.as_str() {
        "hevc" | "h265" | "hvc1" | "hev1" => "HEVC".to_owned(),
        "h264" | "avc" | "avc1" | "avc3" => "H.264".to_owned(),
        "av1" | "av01" => "AV1".to_owned(),
        "vp9" | "vp09" | "vp90" => "VP9".to_owned(),
        "mpeg2video" | "mpeg2" | "mpg2" => "MPEG-2".to_owned(),
        "mpeg4" | "mp4v" => "MPEG-4".to_owned(),
        "vc1" | "wvc1" => "VC-1".to_owned(),
        _ => upper(&id),
    })
}

/// Apple's audio codec names by the token an id contains, first match wins (TrackLabels.audioCodec).
const AUDIO_CODECS: [(&str, &str); 10] = [
    ("eac3", "EAC3"),
    ("e-ac-3", "EAC3"),
    ("ec-3", "EAC3"),
    ("ac3", "AC3"),
    ("ac-3", "AC3"),
    ("aac", "AAC"),
    ("mp3", "MP3"),
    ("truehd", "TrueHD"),
    ("dts", "DTS"),
    ("flac", "FLAC"),
];

/// Apple's audio codec names: "EAC3", "AAC", "TrueHD"... Others show in capitals.
pub fn audio_codec(codec: Option<&str>) -> Option<String> {
    let id = lower(non_empty(codec)?);
    let known = AUDIO_CODECS.iter().find(|(token, _)| id.contains(token));
    Some(known.map_or_else(|| upper(&id), |(_, name)| (*name).to_owned()))
}

/// Apple's channel layouts: "Mono", "Stereo", "5.1", "7.1", otherwise a count ("3 channels").
pub fn channel_layout(channels: Option<i64>) -> Option<String> {
    named_layout(channels, "channels")
}

/// A layout's name, else the count with `unit`; `None` without channels.
pub(super) fn named_layout(channels: Option<i64>, unit: &str) -> Option<String> {
    let count = channels.filter(|&count| count > 0)?;
    Some(match count {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        6 => "5.1".to_owned(),
        8 => "7.1".to_owned(),
        _ => format!("{count} {unit}"),
    })
}

/// A frame rate as Apple shows it: at most three decimals, trailing zeros dropped ("23.976 fps", "24 fps").
pub fn frame_rate(fps: Option<f64>) -> Option<String> {
    fps.filter(|fps| fps.is_finite() && *fps > 0.0)
        .map(|fps| trimmed_number(fps) + " fps")
}

/// A playback rate as Apple shows it: "1×", "1.25×".
pub fn rate(rate: f64) -> String {
    trimmed_number(rate) + "×"
}

/// The playback phase (Apple's playerStatsPhase labels), from the C# enum's name.
pub fn phase(phase: Option<&str>) -> Option<&'static str> {
    const PHASES: [&str; 7] = [
        "Loading",
        "Playing",
        "Paused",
        "Seeking",
        "Rebuffering",
        "Ended",
        "Error",
    ];
    PHASES.into_iter().find(|&name| Some(name) == phase)
}

/// Apple's delivery labels for the server's delivery ids; another id shows with its underscores as spaces.
pub fn delivery(delivery: Option<&str>) -> Option<String> {
    let id = metadata_id(delivery)?.to_ascii_lowercase();
    Some(match id.as_str() {
        "original_http" => "Original HTTP".to_owned(),
        "progressive" => "Progressive".to_owned(),
        "server_remux_progressive" => "Server Remux".to_owned(),
        "server_remux_hls" => "Server Remux HLS".to_owned(),
        "server_transcode_hls" => "Server Transcode HLS".to_owned(),
        _ => id.replace('_', " "),
    })
}

/// Apple's play method: direct play, or the server's remux or transcode.
pub fn play_method(delivery: Option<&str>) -> Option<&'static str> {
    match metadata_id(delivery)?.to_ascii_lowercase().as_str() {
        "original_http" | "progressive" => Some("Direct play"),
        "server_remux_progressive" | "server_remux_hls" => Some("Remuxed by the server"),
        "server_transcode_hls" => Some("Transcoded by the server"),
        _ => None,
    }
}

/// Apple's container names ("MKV", "MPEG-TS", "MOV", "MP4"); another container shows as the server names it.
pub fn container(container: Option<&str>) -> Option<String> {
    let value = metadata_id(container)?;
    Some(match value.to_ascii_lowercase().as_str() {
        "matroska" | "mkv" => "MKV".to_owned(),
        "mpegts" | "mpeg-ts" | "ts" => "MPEG-TS".to_owned(),
        "quicktime" | "mov" => "MOV".to_owned(),
        "mp4" | "m4v" => value.to_ascii_uppercase(),
        _ => value.to_owned(),
    })
}

/// Readable text for silo-server's plan decision_reason (internal/playback/plan_v3.go). The official clients never show
/// it, so the wording is Bale's. Unknown codes still show, with underscores as spaces; the ordinary direct-play reason
/// adds nothing and is dropped.
pub fn decision_reason(code: Option<&str>) -> Option<String> {
    let code = metadata_id(code)?.to_ascii_lowercase();
    let text = match code.as_str() {
        "validated_original_playback" => return None,
        "client_managed_dynamic_range" => "player handles HDR",
        "client_dv8_base_layer" => "Dolby Vision 8 as its base layer",
        "client_dv7_to_dv81" => "Dolby Vision 7 converted to 8.1",
        "client_dv7_to_hdr10" => "Dolby Vision 7 → HDR10 base layer",
        "container_normalization" => "container not supported",
        "audio_adaptation" | "hls_audio_adaptation" => "audio converted",
        "hls_packaging_required" => "repackaged for streaming",
        "subtitle_burn_in_required" => "subtitles burned in",
        "evidence_insufficient_for_direct" => "video support unconfirmed",
        "quality_auto_source" => "video not supported",
        "quality_original" => "original quality",
        "quality_fixed_rung" => "quality setting",
        "quality_device_limit" => "above max resolution",
        "quality_bandwidth_limit" => "connection too slow",
        "quality_bandwidth_cap" => "bandwidth cap",
        _ => return Some(code.replace('_', " ")),
    };
    Some(text.to_owned())
}

/// "999 bps", "13 Kbps", "1.3 Mbps". Java's Formatter rounds halves up; .NET's and Rust's formats alone use ties-to-even.
pub fn bitrate(bps: i64) -> String {
    if bps >= 1_000_000 {
        format!("{:.1} Mbps", round_half_away(bps as f64 / 1_000_000.0, 1))
    } else if bps >= 1_000 {
        format!("{:.0} Kbps", (bps as f64 / 1_000.0).round())
    } else {
        format!("{bps} bps")
    }
}

/// `ToString("N0")` with the invariant culture, of a count that is not negative; `None` for one that is.
pub fn grouped_count(count: Option<i64>) -> Option<String> {
    let digits = count.filter(|&count| count >= 0)?.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    Some(text)
}

/// `Math.Round(value, 3, MidpointRounding.AwayFromZero).ToString("0.###")` with the invariant culture.
pub fn trimmed_number(value: f64) -> String {
    let rounded = round_half_away(value, 3);
    let text = format_fixed(rounded, 3);
    if rounded.is_finite() {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_half_away_from_zero_and_drop_zeros() {
        assert_eq!(
            frame_rate(Some(24_000.0 / 1001.0)).as_deref(),
            Some("23.976 fps")
        );
        assert_eq!(rate(1.0625), "1.063×");
        assert_eq!(rate(100.0), "100×");
        assert_eq!(rate(1e18), "1000000000000000000×");
        assert_eq!(rate(f64::NAN), "NaN×");
        for unknown in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(frame_rate(Some(unknown)), None);
        }
        for (fps, text) in [(24.0, "24 fps"), (59.940_059_94, "59.94 fps")] {
            assert_eq!(frame_rate(Some(fps)).as_deref(), Some(text));
        }
        assert_eq!(frame_rate(None), None);
    }

    #[test]
    fn a_bitrate_has_the_unit_that_fits() {
        for (bps, text) in [
            (-5, "-5 bps"),
            (0, "0 bps"),
            (999, "999 bps"),
            (1000, "1 Kbps"),
            (12_500, "13 Kbps"),
            (999_999, "1000 Kbps"),
            (1_000_000, "1.0 Mbps"),
            (1_250_000, "1.3 Mbps"),
            (151_300_000, "151.3 Mbps"),
        ] {
            assert_eq!(bitrate(bps), text);
        }
    }

    #[test]
    fn codecs_and_containers_have_apples_names() {
        for (codec, name) in [
            ("hevc", "HEVC"),
            ("h264", "H.264"),
            ("av01", "AV1"),
            ("vp9", "VP9"),
            ("mpeg2video", "MPEG-2"),
            ("mp4v", "MPEG-4"),
            ("vc1", "VC-1"),
            ("theora", "THEORA"),
        ] {
            assert_eq!(video_codec(Some(codec)).as_deref(), Some(name));
        }
        for (codec, name) in [
            ("eac3", "EAC3"),
            ("ac-3", "AC3"),
            ("aac_latm", "AAC"),
            ("truehd", "TrueHD"),
            ("dts-hd", "DTS"),
            ("opus", "OPUS"),
        ] {
            assert_eq!(audio_codec(Some(codec)).as_deref(), Some(name));
        }
        for (id, name) in [
            ("matroska", "MKV"),
            ("mkv", "MKV"),
            ("mpegts", "MPEG-TS"),
            ("mov", "MOV"),
            ("mp4", "MP4"),
            ("webm", "webm"),
        ] {
            assert_eq!(container(Some(id)).as_deref(), Some(name));
        }
    }

    #[test]
    fn channels_have_the_name_of_their_layout() {
        for (channels, name) in [
            (Some(1), Some("Mono")),
            (Some(2), Some("Stereo")),
            (Some(6), Some("5.1")),
            (Some(8), Some("7.1")),
            (Some(3), Some("3 channels")),
            (Some(0), None),
            (None, None),
        ] {
            assert_eq!(channel_layout(channels).as_deref(), name);
        }
    }

    #[test]
    fn a_delivery_has_a_name_and_a_way_to_play() {
        for (id, way, name) in [
            ("original_http", Some("Direct play"), "Original HTTP"),
            ("progressive", Some("Direct play"), "Progressive"),
            (
                "server_remux_progressive",
                Some("Remuxed by the server"),
                "Server Remux",
            ),
            (
                "server_remux_hls",
                Some("Remuxed by the server"),
                "Server Remux HLS",
            ),
            (
                "server_transcode_hls",
                Some("Transcoded by the server"),
                "Server Transcode HLS",
            ),
            ("some_new_delivery", None, "some new delivery"),
        ] {
            assert_eq!(play_method(Some(id)), way);
            assert_eq!(delivery(Some(id)).as_deref(), Some(name));
        }
    }

    /// Every reason that silo-server's plan_v3.go can give. None may show as its code.
    #[test]
    fn a_reason_reads_as_text() {
        for code in [
            "client_managed_dynamic_range",
            "client_dv8_base_layer",
            "client_dv7_to_dv81",
            "client_dv7_to_hdr10",
            "container_normalization",
            "audio_adaptation",
            "hls_audio_adaptation",
            "hls_packaging_required",
            "subtitle_burn_in_required",
            "evidence_insufficient_for_direct",
            "quality_auto_source",
            "quality_original",
            "quality_fixed_rung",
            "quality_device_limit",
            "quality_bandwidth_limit",
            "quality_bandwidth_cap",
        ] {
            assert_ne!(decision_reason(Some(code)), Some(code.replace('_', " ")));
        }
        for (code, text) in [
            (
                Some("subtitle_burn_in_required"),
                Some("subtitles burned in"),
            ),
            (Some("hls_audio_adaptation"), Some("audio converted")),
            (Some("quality_bandwidth_limit"), Some("connection too slow")),
            (Some(" Quality_Device_Limit "), Some("above max resolution")),
            (Some("some_future_reason"), Some("some future reason")),
            (Some("validated_original_playback"), None),
            (Some(""), None),
            (None, None),
        ] {
            assert_eq!(decision_reason(code).as_deref(), text);
        }
    }

    #[test]
    fn counts_are_grouped() {
        let group = |count| grouped_count(Some(count));
        assert_eq!(group(0).as_deref(), Some("0"));
        assert_eq!(group(999).as_deref(), Some("999"));
        assert_eq!(group(1000).as_deref(), Some("1,000"));
        assert_eq!(
            group(i64::MAX).as_deref(),
            Some("9,223,372,036,854,775,807")
        );
        assert_eq!(group(-1), None);
        assert_eq!(grouped_count(None), None);
    }
}
