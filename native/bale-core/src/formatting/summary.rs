//! The Detail page's Version, Audio and Subtitles values and the subtitle a start on Auto sends
//! (`PlaybackSummaryValues` in src/Bale.Core/Detail/PlaybackSummary.cs, TvItemDetailScreen.kt).

use serde::{Deserialize, Serialize};

use super::auto_subtitle::{AutoContext, auto_subtitle_ordinal};
use super::track_labels::{audio_value_label, resolved_audio_ordinal, subtitle_value_label};
use super::version_labels::{compact_label, join_tokens, quality};
use super::{SelectArgs, VersionChoice};
use crate::dotnet::is_blank;
use crate::models::{FileVersion, SubtitleTrackSignature};
use crate::track_preferences::combined_subtitle_selection_indexes;

/// What the values depend on: the shown file, the tracks picked on it, and what Auto goes by. No pick is Auto.
#[derive(Clone, Copy, Debug)]
pub struct SummaryChoice<'a> {
    pub version: VersionChoice<'a>,
    /// An ordinal into the file's audio tracks.
    pub audio_index: Option<i32>,
    /// A combined external-first index; -1 is Off.
    pub subtitle_index: Option<i32>,
    /// Whether the device's audio capabilities are known, and the Auto track they give.
    pub automatic_audio_known: bool,
    pub automatic_audio_ordinal: Option<i32>,
    /// The title's own subtitle settings, which win over the profile's `auto_context`.
    pub effective_subtitle_language: Option<&'a str>,
    pub effective_subtitle_mode: Option<&'a str>,
    pub effective_show_forced: Option<bool>,
    pub effective_track_signature: Option<&'a SubtitleTrackSignature>,
    pub auto_context: Option<&'a AutoContext>,
}

/// [`SummaryChoice`] as C# writes it.
#[derive(Deserialize)]
pub struct SummaryArgs {
    select: SelectArgs,
    audio_index: Option<i32>,
    subtitle_index: Option<i32>,
    automatic_audio_known: bool,
    automatic_audio_ordinal: Option<i32>,
    effective_subtitle_language: Option<String>,
    effective_subtitle_mode: Option<String>,
    effective_show_forced: Option<bool>,
    effective_track_signature: Option<SubtitleTrackSignature>,
    auto_context: Option<AutoContext>,
}

impl SummaryArgs {
    pub fn choice(&self) -> SummaryChoice<'_> {
        SummaryChoice {
            version: self.select.choice(),
            audio_index: self.audio_index,
            subtitle_index: self.subtitle_index,
            automatic_audio_known: self.automatic_audio_known,
            automatic_audio_ordinal: self.automatic_audio_ordinal,
            effective_subtitle_language: self.effective_subtitle_language.as_deref(),
            effective_subtitle_mode: self.effective_subtitle_mode.as_deref(),
            effective_show_forced: self.effective_show_forced,
            effective_track_signature: self.effective_track_signature.as_ref(),
            auto_context: self.auto_context.as_ref(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub version: String,
    pub audio: String,
    pub subtitles: String,
    editorial_audio: Option<String>,
    editorial_subtitles: Option<String>,
    editorial_quality: Option<&'static str>,
}

impl Summary {
    /// The line under a hero's title block (ui-spec B.1): "English 5.1 · Subtitles off · 4K". A part that isn't known is
    /// left out, and codec names never appear here.
    pub fn details_line(&self) -> String {
        let subtitles = self.editorial_subtitles.as_deref();
        let subtitles = subtitles.filter(|language| !is_blank(Some(language)));
        join_tokens([
            self.editorial_audio.clone(),
            subtitles.map(|language| format!("Subtitles {language}")),
            self.editorial_quality.map(str::to_owned),
        ])
    }
}

/// `None` without a version: the page shows a skeleton.
pub fn summary(choice: &SummaryChoice) -> Option<Summary> {
    let version = choice.version.version()?;
    // TvItemDetailScreen.kt passes automaticAudioOrdinal after server/pending-choice resolution.
    // Do not replace it with the stale effective index that a pending pick/reset just overlaid.
    let (audio, editorial_audio) = if audio_is_unknown(choice) {
        ("Auto".to_owned(), None)
    } else {
        let (pick, automatic) = (choice.audio_index, choice.automatic_audio_ordinal);
        let value = audio_value_label(version, pick, automatic);
        (value.label.replace("Auto: ", "Auto · "), value.editorial)
    };
    let context = auto_context(choice, version);
    let subtitles = subtitle_value_label(version, choice.subtitle_index, context.as_ref());
    Some(Summary {
        version: version_value(&choice.version, version),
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
pub fn subtitle_launch_index(choice: &SummaryChoice) -> Option<i32> {
    let version = choice.version.version()?;
    let context = auto_context(choice, version)?;
    let tracks = version.subtitle_tracks.as_deref().unwrap_or_default();
    Some(
        auto_subtitle_ordinal(tracks, &context).map_or(-1, |ordinal| {
            combined_subtitle_selection_indexes(tracks)[ordinal]
        }),
    )
}

/// "Auto · 4K", or "4K" for a picked version the item still has.
fn version_value(choice: &VersionChoice, version: &FileVersion) -> String {
    let picked = choice.file_id.is_some_and(|id| {
        let mut files = choice.versions.iter();
        files.any(|file| file.file_id.as_deref() == Some(id))
    });
    let compact = compact_label(version);
    if picked || compact == "Auto" {
        compact
    } else {
        format!("Auto · {compact}")
    }
}

fn audio_is_unknown(choice: &SummaryChoice) -> bool {
    choice.audio_index.is_none() && !choice.automatic_audio_known
}

fn auto_context<'a>(choice: &SummaryChoice<'a>, version: &FileVersion) -> Option<AutoContext> {
    if audio_is_unknown(choice) {
        return None;
    }
    let profile = choice.auto_context;
    let own = |value: Option<&'a str>| value.filter(|value| !is_blank(Some(value)));
    let audio = resolved_audio_ordinal(version, choice.audio_index, choice.automatic_audio_ordinal);
    Some(AutoContext {
        preferred_language: own(choice.effective_subtitle_language)
            .or_else(|| profile?.preferred_language.as_deref())
            .map(str::to_owned),
        mode: own(choice.effective_subtitle_mode)
            .or_else(|| profile?.mode.as_deref())
            .map(str::to_owned),
        show_forced: choice
            .effective_show_forced
            .or_else(|| Some(profile?.show_forced))
            .unwrap_or(false),
        audio_language: audio
            .and_then(|ordinal| version.audio_tracks.as_ref()?[ordinal].language.clone()),
        track_signature: choice
            .effective_track_signature
            .or_else(|| profile?.track_signature.as_ref())
            .cloned(),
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
            "effective_show_forced": null, "effective_track_signature": null, "auto_context": null });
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
        let summary = summary(&args.choice()).unwrap();
        assert_eq!(summary.version, "Auto · 4K");
        assert_eq!(summary.audio, "Auto · English · EAC3 · 5.1");
        assert_eq!(summary.subtitles, "Auto · French · SRT");
        assert_eq!(summary.editorial_audio.as_deref(), Some("English 5.1"));
        assert_eq!(subtitle_launch_index(&args.choice()), Some(0));
    }

    #[test]
    fn the_titles_own_subtitle_settings_win() {
        let context = json!({ "preferred_language": "fr", "mode": "always", "show_forced": false,
            "audio_language": null, "track_signature": null });
        let own = args(json!({ "auto_context": context, "effective_subtitle_mode": "off" }));
        assert_eq!(summary(&own.choice()).unwrap().subtitles, "Auto · None");
        assert_eq!(subtitle_launch_index(&own.choice()), Some(-1));
    }

    #[test]
    fn unknown_audio_says_nothing_about_auto_subtitles() {
        let unknown = args(json!({ "automatic_audio_known": false }));
        let values = summary(&unknown.choice()).unwrap();
        assert_eq!(
            (values.audio.as_str(), values.subtitles.as_str()),
            ("Auto", "Auto")
        );
        assert_eq!(values.editorial_audio, None);
        assert_eq!(subtitle_launch_index(&unknown.choice()), None);
        let none = args(json!({ "select": { "versions": [] } }));
        assert_eq!(summary(&none.choice()), None);
    }
}
