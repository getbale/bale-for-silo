//! The Detail page's Version, Audio and Subtitles values and the subtitle a start on Auto sends
//! (`PlaybackSummaryValues` in src/Bale.Core/Detail/PlaybackSummary.cs, TvItemDetailScreen.kt).

use serde::{Deserialize, Serialize};

use super::auto_subtitle::{AutoContext, auto_subtitle_ordinal};
use super::track_labels::{audio_value_label, resolved_audio_ordinal, subtitle_value_label};
use super::version_labels::{compact_label, quality};
use super::{SelectArgs, select_version};
use crate::dotnet::is_blank;
use crate::language::LanguageNames;
use crate::models::{FileVersion, SubtitleTrackSignature};
use crate::track_preferences::combined_subtitle_selection_indexes;

#[derive(Deserialize)]
pub struct SummaryArgs {
    select: SelectArgs,
    audio_index: Option<i32>,
    subtitle_index: Option<i32>,
    /// Whether the device's audio capabilities are known, and the Auto track they give.
    automatic_audio_known: bool,
    automatic_audio_ordinal: Option<i32>,
    /// The title's own subtitle settings, which win over the profile's `auto_context`.
    effective_subtitle_language: Option<String>,
    effective_subtitle_mode: Option<String>,
    effective_show_forced: Option<bool>,
    effective_track_signature: Option<SubtitleTrackSignature>,
    auto_context: Option<AutoContext>,
    language_names: LanguageNames,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Summary {
    version: String,
    audio: String,
    subtitles: String,
    editorial_audio: Option<String>,
    editorial_subtitles: Option<String>,
    editorial_quality: Option<&'static str>,
}

/// `None` without a version: the page shows a skeleton.
pub fn summary(args: &SummaryArgs) -> Option<Summary> {
    let version = shown_version(args)?;
    let names = &args.language_names;
    // TvItemDetailScreen.kt passes automaticAudioOrdinal after server/pending-choice resolution.
    // Do not replace it with the stale effective index that a pending pick/reset just overlaid.
    let (audio, editorial_audio) = if audio_is_unknown(args) {
        ("Auto".to_owned(), None)
    } else {
        let (pick, automatic) = (args.audio_index, args.automatic_audio_ordinal);
        let value = audio_value_label(version, pick, automatic, names);
        (value.label.replace("Auto: ", "Auto · "), value.editorial)
    };
    let context = auto_context(args, version);
    let subtitles = subtitle_value_label(version, args.subtitle_index, context.as_ref(), names);
    Some(Summary {
        version: version_value(args, version),
        audio,
        subtitles: subtitles.label.replace("Auto - ", "Auto · "),
        editorial_audio,
        editorial_subtitles: subtitles.editorial,
        editorial_quality: quality(version),
    })
}

/// TvItemDetailScreen.kt's subtitleLaunchSelection: exactly what the Subtitles value shows on Auto, from the same
/// version and Auto context, ready for the start request. A V3 start without a subtitle index means Off, so Auto must
/// send its own preview, or -1 for "Auto · None". `None` only when the value cannot say yet.
pub fn subtitle_launch_index(args: &SummaryArgs) -> Option<i32> {
    let version = shown_version(args)?;
    let context = auto_context(args, version)?;
    let tracks = version.subtitle_tracks.as_deref().unwrap_or_default();
    Some(
        auto_subtitle_ordinal(tracks, &context).map_or(-1, |ordinal| {
            combined_subtitle_selection_indexes(tracks)[ordinal]
        }),
    )
}

fn shown_version(args: &SummaryArgs) -> Option<&FileVersion> {
    select_version(&args.select).map(|index| &args.select.versions[index])
}

/// "Auto · 4K", or "4K" for a picked version the item still has.
fn version_value(args: &SummaryArgs, version: &FileVersion) -> String {
    let picked = args.select.selected_file_id.is_some()
        && args
            .select
            .versions
            .iter()
            .any(|file| file.file_id == args.select.selected_file_id);
    let compact = compact_label(version);
    if picked || compact == "Auto" {
        compact
    } else {
        format!("Auto · {compact}")
    }
}

fn audio_is_unknown(args: &SummaryArgs) -> bool {
    args.audio_index.is_none() && !args.automatic_audio_known
}

fn auto_context(args: &SummaryArgs, version: &FileVersion) -> Option<AutoContext> {
    if audio_is_unknown(args) {
        return None;
    }
    let profile = args.auto_context.as_ref();
    let non_blank = |value: &Option<String>| value.clone().filter(|value| !is_blank(Some(value)));
    let audio = resolved_audio_ordinal(version, args.audio_index, args.automatic_audio_ordinal);
    Some(AutoContext {
        preferred_language: non_blank(&args.effective_subtitle_language)
            .or_else(|| profile?.preferred_language.clone()),
        mode: non_blank(&args.effective_subtitle_mode).or_else(|| profile?.mode.clone()),
        show_forced: args
            .effective_show_forced
            .or_else(|| Some(profile?.show_forced))
            .unwrap_or(false),
        audio_language: audio
            .and_then(|ordinal| version.audio_tracks.as_ref()?[ordinal].language.clone()),
        track_signature: args
            .effective_track_signature
            .clone()
            .or_else(|| profile?.track_signature.clone()),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn args(extra: Value) -> SummaryArgs {
        let mut args = json!({ "select": { "versions": [{ "file_id": "a", "resolution": "2160p",
                "audio_tracks": [{ "language": "en", "codec": "eac3", "channels": 6 }],
                "subtitle_tracks": [{ "language": "fr", "codec": "srt", "title": "Auto - x" },
                    { "language": "en", "codec": "srt" }] }] },
            "audio_index": null, "subtitle_index": null, "automatic_audio_known": true,
            "automatic_audio_ordinal": null, "effective_subtitle_language": " ", "effective_subtitle_mode": null,
            "effective_show_forced": null, "effective_track_signature": null, "auto_context": null,
            "language_names": { "en": "English", "fr": "French" } });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(args).unwrap()
    }

    #[test]
    fn auto_values_carry_the_auto_prefix() {
        let context = json!({ "preferred_language": "fr", "mode": null, "show_forced": false, "audio_language": null,
            "track_signature": null });
        let args = args(json!({ "auto_context": context }));
        let summary = summary(&args).unwrap();
        assert_eq!(summary.version, "Auto · 4K");
        assert_eq!(summary.audio, "Auto · English · EAC3 · 5.1");
        assert_eq!(summary.subtitles, "Auto · French · SRT");
        assert_eq!(summary.editorial_audio.as_deref(), Some("English 5.1"));
        assert_eq!(subtitle_launch_index(&args), Some(0));
    }

    #[test]
    fn the_titles_own_subtitle_settings_win() {
        let context = json!({ "preferred_language": "fr", "mode": "always", "show_forced": false,
            "audio_language": null, "track_signature": null });
        let own = args(json!({ "auto_context": context, "effective_subtitle_mode": "off" }));
        assert_eq!(summary(&own).unwrap().subtitles, "Auto · None");
        assert_eq!(subtitle_launch_index(&own), Some(-1));
    }

    #[test]
    fn unknown_audio_says_nothing_about_auto_subtitles() {
        let unknown = args(json!({ "automatic_audio_known": false }));
        let values = summary(&unknown).unwrap();
        assert_eq!(
            (values.audio.as_str(), values.subtitles.as_str()),
            ("Auto", "Auto")
        );
        assert_eq!(values.editorial_audio, None);
        assert_eq!(subtitle_launch_index(&unknown), None);
        assert_eq!(
            summary(&args(json!({ "select": { "versions": [] } }))),
            None
        );
    }
}
