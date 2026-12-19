//! Audio and subtitle track label text (src/Bale.Core/Detail/PlaybackFormatting.Tracks.cs, TvPlaybackFormatting.kt).

use serde::{Deserialize, Serialize};

use super::auto_subtitle::{AutoContext, auto_subtitle_ordinal};
use crate::dotnet::{contains_ignore_case, is_blank, lower, non_empty, upper};
use crate::language::LanguageNames;
use crate::models::{AudioTrack, FileVersion, VersionSubtitleTrack};
use crate::track_preferences::{combined_subtitle_selection_indexes, hearing_impaired_title};

/// A track's value label and the part it gives the details line.
#[derive(Debug, PartialEq)]
pub struct ValueLabel {
    pub label: String,
    pub editorial: Option<String>,
}

impl ValueLabel {
    fn plain(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            editorial: None,
        }
    }

    /// "Off" and "None": the details line says "Subtitles off".
    fn off(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            editorial: Some("off".to_owned()),
        }
    }
}

#[derive(Deserialize)]
pub struct AudioValueArgs {
    version: FileVersion,
    selected: Option<i32>,
    automatic: Option<i32>,
    language_names: LanguageNames,
}

#[derive(Serialize)]
pub struct AudioValue {
    label: String,
    ordinal: Option<usize>,
}

pub fn audio_value(args: &AudioValueArgs) -> AudioValue {
    let names = &args.language_names;
    AudioValue {
        label: audio_value_label(&args.version, args.selected, args.automatic, names).label,
        ordinal: resolved_audio_ordinal(&args.version, args.selected, args.automatic),
    }
}

/// Audio selections are ordinals into audio_tracks, not stream indexes.
pub fn audio_value_label(
    version: &FileVersion,
    selected: Option<i32>,
    automatic: Option<i32>,
    names: &LanguageNames,
) -> ValueLabel {
    let tracks = version.audio_tracks.as_deref().unwrap_or_default();
    let Some(ordinal) = resolved_audio_ordinal(version, selected, automatic) else {
        return ValueLabel::plain("Unknown");
    };
    let track = &tracks[ordinal];
    let language = names.display(track.language.as_deref());
    let layout = audio_layout(track, true);
    let channels = if layout.as_deref() == Some("Atmos") {
        audio_layout(track, false)
    } else {
        layout.clone()
    };
    let editorial = [language.clone(), channels]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let tokens = [
        language,
        normalized_audio_codec(track.codec.as_deref()),
        layout,
    ];
    let tokens = tokens.into_iter().flatten().collect::<Vec<_>>();
    let summary = if tokens.is_empty() {
        useful_audio_title(track.title.as_deref()).unwrap_or_else(|| numbered_track(ordinal))
    } else {
        tokens.join(" · ")
    };
    ValueLabel {
        label: if selected.is_none() {
            format!("Auto: {summary}")
        } else {
            summary
        },
        editorial: (!editorial.is_empty()).then(|| editorial.join(" ")),
    }
}

/// The pick, else the Auto track: the device's, the server's, the default one, the first.
pub fn resolved_audio_ordinal(
    version: &FileVersion,
    selected: Option<i32>,
    automatic: Option<i32>,
) -> Option<usize> {
    let tracks = version
        .audio_tracks
        .as_deref()
        .filter(|tracks| !tracks.is_empty())?;
    [
        selected.map(i64::from),
        automatic.map(i64::from),
        version.effective_audio_track_index,
    ]
    .into_iter()
    .flatten()
    .filter_map(|index| usize::try_from(index).ok())
    .find(|&index| index < tracks.len())
    .or_else(|| tracks.iter().position(|track| track.default == Some(true)))
    .or(Some(0))
}

#[derive(Deserialize)]
pub struct SubtitleValueArgs {
    version: FileVersion,
    selected: Option<i32>,
    auto_context: Option<AutoContext>,
    language_names: LanguageNames,
}

pub fn subtitle_value(args: &SubtitleValueArgs) -> String {
    let context = args.auto_context.as_ref();
    subtitle_value_label(&args.version, args.selected, context, &args.language_names).label
}

/// No pick is Auto, -1 Off; other picks use the combined external-first index space, never the
/// catalog position or the raw stream index.
pub fn subtitle_value_label(
    version: &FileVersion,
    selected: Option<i32>,
    auto_context: Option<&AutoContext>,
    names: &LanguageNames,
) -> ValueLabel {
    let tracks = version.subtitle_tracks.as_deref();
    let Some(selected) = selected else {
        let tracks = tracks.unwrap_or_default();
        if let Some(context) = auto_context {
            return auto_subtitle_ordinal(tracks, context).map_or_else(
                || ValueLabel::off("Auto - None"),
                |ordinal| {
                    let summary = subtitle_summary(&tracks[ordinal], ordinal, names);
                    ValueLabel {
                        label: format!("Auto - {}", summary.label),
                        ..summary
                    }
                },
            );
        }
        // Unknown resolution inputs must not guess from the catalog's Default flag.
        return match tracks {
            [only] => subtitle_summary(only, 0, names),
            _ => ValueLabel::plain("Auto"),
        };
    };
    if selected == -1 {
        return ValueLabel::off("Off");
    }
    let Some(tracks) = tracks else {
        return ValueLabel::plain("On");
    };
    let combined = combined_subtitle_selection_indexes(tracks);
    match combined.iter().position(|&index| index == selected) {
        Some(ordinal) => subtitle_summary(&tracks[ordinal], ordinal, names),
        None => ValueLabel::plain("On"),
    }
}

fn subtitle_summary(
    track: &VersionSubtitleTrack,
    ordinal: usize,
    names: &LanguageNames,
) -> ValueLabel {
    let language = names.display(track.language.as_deref());
    let mut name = language
        .clone()
        .or_else(|| meaningful_subtitle_title(track, names))
        .unwrap_or_else(|| numbered_track(ordinal));
    if title_is_hearing_impaired(track) && !hearing_impaired_title(&name) {
        name.push_str(" (SDH)");
    }
    if is_forced(track) && !contains_ignore_case(Some(&name), "forced") {
        name.push_str(" (Forced)");
    }
    ValueLabel {
        label: match normalized_subtitle_codec(track.codec.as_deref()) {
            Some(codec) => format!("{name} · {codec}"),
            None => name,
        },
        editorial: language,
    }
}

pub(super) fn numbered_track(ordinal: usize) -> String {
    format!("Track {}", ordinal + 1)
}

pub(super) fn is_forced(track: &VersionSubtitleTrack) -> bool {
    track.forced == Some(true) || contains_ignore_case(track.title.as_deref(), "forced")
}

/// The badge reads the title only, as TvPlaybackFormatting.kt; the Auto resolver also reads the flag.
pub(super) fn title_is_hearing_impaired(track: &VersionSubtitleTrack) -> bool {
    hearing_impaired_title(track.title.as_deref().unwrap_or_default())
}

/// PlaybackSubtitleChoices.kt isUnplayableSubtitle (Android 461240c6d): an embedded track with no codec is one the
/// server's probe did not recognise, so no route can send or burn it in and a start that names it is refused. A
/// downloaded track can arrive without a codec and still play.
pub fn is_unplayable_subtitle(track: &VersionSubtitleTrack) -> bool {
    track.external != Some(true) && is_blank(track.codec.as_deref())
}

/// A subtitle title that says more than the language, codec and badges already do.
pub(super) fn meaningful_subtitle_title(
    track: &VersionSubtitleTrack,
    names: &LanguageNames,
) -> Option<String> {
    let title = non_empty(track.title.as_deref())?;
    let lowered = lower(title);
    let language = track.language.as_deref();
    let codec = track.codec.as_deref();
    let repeats = |known: Option<String>| known.is_some_and(|known| lower(&known) == lowered);
    let generic = matches!(
        lowered.as_str(),
        "subtitle" | "subtitles" | "forced" | "sdh" | "cc" | "hearing impaired"
    );
    let file_name = [".srt", ".ass", ".ssa", ".vtt", ".sub", ".sup", ".idx"]
        .iter()
        .any(|suffix| lowered.ends_with(suffix));
    if generic
        || repeats(names.display(language))
        || repeats(non_empty(language).map(str::to_owned))
        || repeats(normalized_subtitle_codec(codec))
        || repeats(codec.map(str::to_owned))
        || title.encode_utf16().count() > 28
        || title.contains('[')
        || file_name
    {
        return None;
    }
    Some(display_title(title))
}

/// An audio title that isn't a codec name.
pub(super) fn useful_audio_title(value: Option<&str>) -> Option<String> {
    const CODEC_TERMS: [&str; 9] = [
        "atsc", "a/52", "ac-3", "e-ac-3", "eac3", "truehd", "dts", "aac", "flac",
    ];
    let title = non_empty(value)?;
    let names_codec = CODEC_TERMS
        .iter()
        .any(|term| contains_ignore_case(Some(title), term));
    (!names_codec).then(|| display_title(title))
}

fn display_title(trimmed: &str) -> String {
    match lower(trimmed).as_str() {
        "sdh" => "SDH",
        "cc" => "CC",
        "srt" | "subrip" => "SRT",
        "webvtt" | "vtt" => "WebVTT",
        _ => trimmed,
    }
    .to_owned()
}

pub(super) fn normalized_audio_codec(codec: Option<&str>) -> Option<String> {
    let value = lower(non_empty(codec)?);
    let has = |needle: &str| value.contains(needle);
    let named = if has("eac3") || has("e-ac-3") || has("ec-3") {
        "EAC3"
    } else if has("ac3") || has("ac-3") {
        "AC3"
    } else if has("aac") {
        "AAC"
    } else if has("mp3") {
        "MP3"
    } else if has("truehd") {
        "TrueHD"
    } else if has("dts") {
        "DTS"
    } else if has("flac") {
        "FLAC"
    } else {
        return Some(upper(&value));
    };
    Some(named.to_owned())
}

pub(super) fn normalized_subtitle_codec(codec: Option<&str>) -> Option<String> {
    let value = lower(non_empty(codec)?);
    let has = |needle: &str| value.contains(needle);
    let named = if value == "srt" || has("subrip") {
        "SRT"
    } else if has("ass") {
        "ASS"
    } else if has("ssa") {
        "SSA"
    } else if value == "vtt" || has("webvtt") {
        "WebVTT"
    } else if has("pgs") || has("hdmv") {
        "PGS"
    } else if has("dvd") || has("vobsub") {
        "VobSub"
    } else if has("mov_text") || has("tx3g") {
        "TX3G"
    } else {
        return Some(upper(&value));
    };
    Some(named.to_owned())
}

pub(super) fn audio_layout(track: &AudioTrack, include_atmos: bool) -> Option<String> {
    compact_layout(track.layout.as_deref(), track.channels, include_atmos)
}

/// The channel label from a layout name ("5.1(side)", "Stereo") or, without one, from the channel count.
pub(super) fn compact_layout(
    layout: Option<&str>,
    channels: Option<i64>,
    include_atmos: bool,
) -> Option<String> {
    let Some(known) = non_empty(layout) else {
        return channel_count(channels);
    };
    let value = lower(known);
    let has = |needle: &str| value.contains(needle);
    let named = if include_atmos && has("atmos") {
        "Atmos"
    } else if has("7.1") {
        "7.1"
    } else if has("5.1") {
        "5.1"
    } else if has("stereo") {
        "Stereo"
    } else if has("atmos") {
        return channel_count(channels);
    } else {
        known
    };
    Some(named.to_owned())
}

fn channel_count(channels: Option<i64>) -> Option<String> {
    Some(match channels? {
        1 => "Mono".to_owned(),
        2 => "Stereo".to_owned(),
        6 => "5.1".to_owned(),
        8 => "7.1".to_owned(),
        other => format!("{other}ch"),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn names() -> LanguageNames {
        serde_json::from_value(json!({ "en": "English", "es": "Spanish" })).unwrap()
    }

    fn version(value: Value) -> FileVersion {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn atmos_shows_in_the_selector_and_channels_in_the_details_line() {
        let version = version(json!({ "audio_tracks": [
            { "language": "eng", "codec": "eac3", "layout": "5.1 Atmos", "channels": 6 },
            { "title": "Director", "default": true },
            { "title": "AAC stereo" }] }));
        let value =
            |selected, automatic| audio_value_label(&version, selected, automatic, &names());
        assert_eq!(value(Some(0), None).label, "English · EAC3 · Atmos");
        assert_eq!(
            value(Some(0), None).editorial.as_deref(),
            Some("English 5.1")
        );
        assert_eq!(value(None, None).label, "Auto: Director");
        assert_eq!(value(Some(9), Some(2)).label, "Track 3");
        assert_eq!(value(Some(-1), Some(0)).label, "English · EAC3 · Atmos");
    }

    #[test]
    fn no_audio_tracks_are_unknown() {
        let value = audio_value_label(
            &version(json!({ "audio_tracks": [] })),
            None,
            None,
            &names(),
        );
        assert_eq!(value, ValueLabel::plain("Unknown"));
    }

    #[test]
    fn subtitle_picks_use_the_combined_index() {
        let version = version(json!({ "subtitle_tracks": [
            { "language": "en", "codec": "subrip", "title": "English SDH" },
            { "language": "es", "codec": "ass", "external": true, "forced": true }] }));
        let value = |selected| subtitle_value_label(&version, selected, None, &names());
        assert_eq!(value(Some(0)).label, "Spanish (Forced) · ASS");
        assert_eq!(value(Some(1)).label, "English (SDH) · SRT");
        assert_eq!(value(Some(1)).editorial.as_deref(), Some("English"));
        assert_eq!(value(Some(-1)), ValueLabel::off("Off"));
        assert_eq!(value(Some(7)).label, "On");
        assert_eq!(value(None).label, "Auto");
    }

    #[test]
    fn titles_that_repeat_known_facts_are_dropped() {
        let title = |title: &str| {
            let track = VersionSubtitleTrack {
                title: Some(title.to_owned()),
                language: Some("eng".to_owned()),
                codec: Some("subrip".to_owned()),
                ..Default::default()
            };
            meaningful_subtitle_title(&track, &names())
        };
        for dropped in [
            "ENGLISH",
            "eng",
            "srt",
            "SubRip",
            "Forced",
            "a.srt",
            "x [y]",
            "0123456789012345678901234567 9",
        ] {
            assert_eq!(title(dropped), None, "{dropped}");
        }
        assert_eq!(title(" vtt ").as_deref(), Some("WebVTT"));
        // 28 UTF-16 units fit, 30 don't: an emoji counts twice.
        assert!(title(&"😀".repeat(14)).is_some() && title(&"😀".repeat(15)).is_none());
    }

    #[test]
    fn channel_counts_name_the_usual_layouts() {
        let count = |channels| compact_layout(None, Some(channels), true).unwrap();
        assert_eq!(
            [1, 2, 6, 8, 3].map(count),
            ["Mono", "Stereo", "5.1", "7.1", "3ch"]
        );
        assert_eq!(
            compact_layout(Some(" quad "), Some(2), true).as_deref(),
            Some("quad")
        );
    }
}
