//! A version's label text (`PlaybackFormatting.VersionCompactLabel`, `VersionShortLabel` and `VersionDetailLabel` in
//! src/Bale.Core/Detail; TvPlaybackFormatting.kt) and its quality, "4K" (`DetailsLine.Landing`).

use serde::{Deserialize, Serialize};

use super::track_labels::{compact_layout, normalized_audio_codec, resolved_audio_ordinal};
use super::{hdr_format_indicates_dolby_vision, is_dolby_vision, resolution_rank};
use crate::dotnet::{is_blank, lower, non_empty, upper};
use crate::models::FileVersion;

#[derive(Debug, PartialEq, Serialize)]
pub struct VersionLabels {
    pub compact: String,
    pub short: String,
    pub detail: String,
    pub quality: Option<&'static str>,
}

pub fn version_labels(version: &FileVersion) -> VersionLabels {
    VersionLabels {
        compact: compact_label(version),
        short: short_label(version),
        detail: detail_label(version),
        quality: quality(version),
    }
}

/// Only resolution and dynamic range appear in the quiet readout, never codecs.
pub fn compact_label(version: &FileVersion) -> String {
    // The pinned API has dimensions instead of VideoTrack.resolution (TvPlaybackFormatting.kt).
    let resolution = non_empty(version.resolution.as_deref())
        .map(str::to_owned)
        .or_else(|| first_height(version).map(|height| format!("{height}p")));
    or_auto(join_tokens([
        display_resolution(resolution.as_deref()),
        dynamic_range(version).map(str::to_owned),
    ]))
}

/// A Version row's title: resolution, video codec, dynamic range and the Auto audio track's codec.
pub fn short_label(version: &FileVersion) -> String {
    let audio_codec = resolved_audio_ordinal(version, None, None)
        .and_then(|ordinal| version.audio_tracks.as_ref()?[ordinal].codec.as_deref());
    let video_codec = non_empty(version.codec_video.as_deref()).or_else(|| {
        let tracks = version.video_tracks.iter().flatten();
        tracks
            .filter_map(|track| non_empty(track.codec.as_deref()))
            .next()
    });
    or_auto(join_tokens([
        display_resolution(version.resolution.as_deref()),
        normalized_video_codec(video_codec),
        dynamic_range(version).map(str::to_owned),
        normalized_audio_codec(audio_codec.or(version.codec_audio.as_deref())),
    ]))
}

/// A Version row's second line: video codec, container and size.
pub fn detail_label(version: &FileVersion) -> String {
    join_tokens([
        normalized_video_codec(version.codec_video.as_deref()),
        non_empty(version.container.as_deref()).map(upper),
        file_size_label(version.file_size),
    ])
}

/// The details line's "HD" or "4K": the higher of the version's label and its picture's own height, since a
/// widescreen 4K picture is only about 1600 lines tall.
pub fn quality(version: &FileVersion) -> Option<&'static str> {
    let labelled = i64::from(resolution_rank(version.resolution.as_deref()));
    quality_for_height(first_height(version).unwrap_or(0).max(labelled))
}

/// "HD" from 720 lines, "4K" from 2160; `None` below that.
fn quality_for_height(height: i64) -> Option<&'static str> {
    match height {
        2160.. => Some("4K"),
        720.. => Some("HD"),
        _ => None,
    }
}

#[derive(Deserialize)]
pub struct LandingArgs {
    resolution: Option<String>,
    audio_channels: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct LandingParts {
    audio: Option<String>,
    quality: Option<&'static str>,
}

/// The parts a landing card's overlay values give its details line (`DetailsLine.Landing`).
pub fn landing_parts(args: &LandingArgs) -> LandingParts {
    card_parts(args.resolution.as_deref(), args.audio_channels.as_deref())
}

/// The details line a landing card's overlay values make: "5.1 · 4K".
pub fn landing_line(resolution: Option<&str>, audio_channels: Option<&str>) -> String {
    let parts = card_parts(resolution, audio_channels);
    join_tokens([parts.audio, parts.quality.map(str::to_owned)])
}

fn card_parts(resolution: Option<&str>, audio_channels: Option<&str>) -> LandingParts {
    LandingParts {
        audio: compact_layout(audio_channels, None, false),
        quality: quality_for_height(i64::from(resolution_rank(resolution))),
    }
}

/// `string.Join(" · ", tokens)` without the missing and blank ones.
pub(super) fn join_tokens(tokens: impl IntoIterator<Item = Option<String>>) -> String {
    let known: Vec<String> = tokens
        .into_iter()
        .flatten()
        .filter(|token| !is_blank(Some(token)))
        .collect();
    known.join(" · ")
}

fn or_auto(label: String) -> String {
    if label.is_empty() {
        "Auto".to_owned()
    } else {
        label
    }
}

fn first_height(version: &FileVersion) -> Option<i64> {
    let mut tracks = version.video_tracks.iter().flatten();
    tracks.find_map(|track| track.height.filter(|&height| height > 0))
}

fn dynamic_range(version: &FileVersion) -> Option<&'static str> {
    if is_dolby_vision(version) {
        Some("DV")
    } else if is_hdr(version) {
        Some("HDR")
    } else {
        None
    }
}

fn is_hdr(version: &FileVersion) -> bool {
    version.hdr == Some(true)
        || version.video_tracks.iter().flatten().any(|track| {
            track.hdr10_plus == Some(true)
                || is_hdr_range(track.video_range_type.as_deref())
                || is_hdr_range(track.video_range.as_deref())
        })
}

// The pinned VideoTrack has video_range[_type], not Android's hdr / hdr_format fields.
fn is_hdr_range(value: Option<&str>) -> bool {
    non_empty(value).map(lower).is_some_and(|range| {
        range.contains("hdr")
            || range.contains("hlg")
            || hdr_format_indicates_dolby_vision(Some(&range))
    })
}

fn display_resolution(value: Option<&str>) -> Option<String> {
    let token = non_empty(value)?;
    let label = lower(token);
    let has = |needle: &str| label.contains(needle);
    let named = if has("4320") || has("8k") {
        "8K"
    } else if has("2160") || label == "4k" || has("uhd") {
        "4K"
    } else if has("1080") {
        "1080P"
    } else if has("720") {
        "720P"
    } else {
        return Some(upper(token));
    };
    Some(named.to_owned())
}

fn normalized_video_codec(codec: Option<&str>) -> Option<String> {
    let value = lower(non_empty(codec)?);
    let has = |needle: &str| value.contains(needle);
    Some(if has("hevc") || has("h265") {
        "HEVC".to_owned()
    } else if has("av1") {
        "AV1".to_owned()
    } else if has("avc") || has("h264") {
        "H.264".to_owned()
    } else {
        upper(&value)
    })
}

fn file_size_label(bytes: Option<i64>) -> Option<String> {
    let bytes = bytes.filter(|&bytes| bytes > 0)?;
    Some(if bytes >= 1_000_000_000 {
        format!("{:.2} GB", bytes as f64 / 1_000_000_000.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::formatting::test_files::file;

    fn labels(version: Value) -> VersionLabels {
        version_labels(&file(version))
    }

    fn compact(version: Value) -> String {
        compact_label(&file(version))
    }

    #[test]
    fn compact_version_uses_display_resolution() {
        for (resolution, expected) in [
            (Some("8K"), "8K"),
            (Some("4320p"), "8K"),
            (Some("2160p"), "4K"),
            (Some("4k"), "4K"),
            (Some("UHD"), "4K"),
            (Some("1080p"), "1080P"),
            (Some("720p"), "720P"),
            (None, "Auto"),
            (Some("  "), "Auto"),
        ] {
            assert_eq!(compact(json!({ "resolution": resolution })), expected);
        }
    }

    #[test]
    fn compact_version_keeps_resolution_and_dynamic_range_only() {
        let mut file = json!({ "resolution": "2160p", "codec_video": "hevc", "codec_audio": "truehd", "hdr": true });
        assert_eq!(compact(file.clone()), "4K · HDR");
        file["video_tracks"] =
            json!([{ "codec": "hevc", "dolby_vision": "Profile 8", "dv_profile": 8 }]);
        assert_eq!(compact(file), "4K · DV");
    }

    #[test]
    fn compact_version_uses_available_track_dimensions_and_range() {
        for (range, expected) in [
            ("HDR10", "1080P · HDR"),
            ("Dolby Vision", "1080P · DV"),
            ("SDR", "1080P"),
        ] {
            let track = json!({ "height": 1080, "video_range_type": range });
            assert_eq!(compact(json!({ "video_tracks": [track] })), expected);
        }
    }

    #[test]
    fn a_full_version_fills_every_label() {
        let labels = labels(
            json!({ "resolution": "2160p", "codec_video": "hevc", "container": "mkv",
            "file_size": 12_345_678_901i64, "codec_audio": "aac", "effective_audio_track_index": 1,
            "video_tracks": [{ "height": 1600, "video_range_type": "HDR10" }],
            "audio_tracks": [{ "codec": "aac" }, { "codec": "truehd" }] }),
        );
        assert_eq!(labels.compact, "4K · HDR");
        assert_eq!(labels.short, "4K · HEVC · HDR · TrueHD");
        assert_eq!(labels.detail, "HEVC · MKV · 12.35 GB");
        // A widescreen 4K picture has fewer than 2160 lines; the label says what it is.
        assert_eq!(labels.quality, Some("4K"));
    }

    #[test]
    fn an_unknown_version_is_auto() {
        let empty = labels(json!({ "resolution": " ", "file_size": 0 }));
        assert_eq!(
            (empty.compact.as_str(), empty.short.as_str()),
            ("Auto", "Auto")
        );
        assert_eq!((empty.detail.as_str(), empty.quality), ("", None));
        let odd = labels(
            json!({ "resolution": "576i", "video_tracks": [{ "codec": " " }, { "codec": "vp9" }],
            "codec_audio": "opus", "file_size": 1_200_000 }),
        );
        assert_eq!(
            (odd.compact.as_str(), odd.short.as_str()),
            ("576I", "576I · VP9 · OPUS")
        );
        assert_eq!(odd.detail, "1.2 MB");
        let height = labels(
            json!({ "video_tracks": [{ "height": 0 }, { "height": 800, "dv_profile": 5 }] }),
        );
        assert_eq!(
            (height.compact.as_str(), height.quality),
            ("800P · DV", Some("HD"))
        );
    }

    #[test]
    fn landing_shows_only_channels_and_quality() {
        let parts = |resolution: Option<&str>, channels: Option<&str>| {
            let parts = landing_parts(&LandingArgs {
                resolution: resolution.map(str::to_owned),
                audio_channels: channels.map(str::to_owned),
            });
            (parts.audio, parts.quality)
        };
        assert_eq!(
            parts(Some("UHD"), Some("5.1(side)")),
            (Some("5.1".into()), Some("4K"))
        );
        assert_eq!(parts(Some("480p"), Some("Atmos")), (None, None));
        assert_eq!(parts(None, Some(" ")), (None, None));
    }
}
