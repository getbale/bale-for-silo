//! The title page's Version, Audio and Subtitles values and the subtitle a start on Auto sends (TvItemDetailScreen.kt).

use super::VersionChoice;
use super::auto_subtitle::{AutoContext, auto_subtitle_ordinal};
use super::track_labels::{audio_value_label, resolved_audio_ordinal, subtitle_value_label};
use super::version_labels::{compact_label, join_tokens, quality};
use crate::dotnet::is_blank;
use crate::models::{FileVersion, SubtitleTrackSignature};
use crate::track_preferences::combined_subtitle_selection_indexes;

/// What the values depend on: the shown file, the tracks picked on it, and what Auto goes by. No pick is Auto.
#[derive(Clone, Copy, Debug, Default)]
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

#[derive(Clone, Debug, PartialEq)]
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
        track_signature: choice.effective_track_signature.cloned(),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::formatting::test_files::files;

    fn tracks() -> Value {
        json!({ "audio_tracks": [{ "language": "eng", "codec": "eac3", "layout": "5.1" }],
            "subtitle_tracks": [{ "language": "eng", "codec": "subrip" }] })
    }

    /// A film in 4K HDR with one track of each kind.
    fn film() -> Vec<FileVersion> {
        let mut file = tracks();
        (file["file_id"], file["resolution"], file["hdr"]) =
            (json!("file"), json!("2160p"), json!(true));
        files(json!([file]))
    }

    /// Nothing is picked, and it is known what Auto goes by.
    fn auto(versions: &[FileVersion]) -> SummaryChoice<'_> {
        SummaryChoice {
            version: VersionChoice {
                versions,
                ..Default::default()
            },
            automatic_audio_known: true,
            ..Default::default()
        }
    }

    fn values(choice: &SummaryChoice) -> [String; 3] {
        let values = summary(choice).unwrap();
        [values.version, values.audio, values.subtitles]
    }

    fn profile(language: &str, mode: Option<&str>) -> AutoContext {
        AutoContext {
            preferred_language: Some(language.to_owned()),
            mode: mode.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn auto_values_carry_the_auto_prefix() {
        let files = files(json!([{ "file_id": "a", "resolution": "2160p",
            "audio_tracks": [{ "language": "en", "codec": "eac3", "channels": 6 }],
            "subtitle_tracks": [{ "language": "fr", "codec": "srt", "title": "Auto - x" },
                { "language": "en", "codec": "srt" }] }]));
        let choice = SummaryChoice {
            effective_subtitle_language: Some(" "),
            auto_context: Some(&profile("fr", None)),
            ..auto(&files)
        };
        assert_eq!(
            values(&choice),
            [
                "Auto · 4K",
                "Auto · English · EAC3 · 5.1",
                "Auto · French · SRT"
            ]
        );
        let line = summary(&choice).unwrap().details_line();
        assert_eq!(line, "English 5.1 · Subtitles French · 4K");
        assert_eq!(subtitle_launch_index(&choice), Some(0));
    }

    #[test]
    fn movie_with_one_version_uses_auto_and_does_not_guess_audio_capabilities() {
        let mut files = film();
        for effective in [None, Some(0)] {
            files[0].effective_audio_track_index = effective;
            let unknown = SummaryChoice {
                automatic_audio_known: false,
                ..auto(&files)
            };
            assert_eq!(
                values(&unknown),
                ["Auto · 4K · HDR", "Auto", "English · SRT"]
            );
            let line = summary(&unknown).unwrap().details_line();
            assert_eq!(line, "Subtitles English · 4K");
        }
    }

    #[test]
    fn movie_with_several_versions_uses_the_best_quality_inside_the_last_played_edition() {
        let mut files = film();
        files.push(FileVersion {
            file_id: Some("1080".to_owned()),
            resolution: Some("1080p".to_owned()),
            ..Default::default()
        });
        let version = |choice: &SummaryChoice| summary(choice).unwrap().version;
        let mut choice = auto(&files);
        assert_eq!(version(&choice), "Auto · 4K · HDR");
        choice.version.last_file_id = Some("1080");
        assert_eq!(version(&choice), "Auto · 4K · HDR");
        choice.version.preferred_quality = Some("1080p");
        assert_eq!(version(&choice), "Auto · 1080P");
    }

    #[test]
    fn later_explicit_selections_have_no_auto_annotations() {
        let files = film();
        let mut choice = SummaryChoice {
            audio_index: Some(0),
            subtitle_index: Some(-1),
            automatic_audio_known: false,
            ..auto(&files)
        };
        choice.version.file_id = Some("file");
        assert_eq!(values(&choice), ["4K · HDR", "English · EAC3 · 5.1", "Off"]);
        let line = summary(&choice).unwrap().details_line();
        assert_eq!(line, "English 5.1 · Subtitles off · 4K");
        choice.version.file_id = Some("missing");
        assert_eq!(summary(&choice).unwrap().version, "Auto · 4K · HDR");
    }

    #[test]
    fn the_titles_own_subtitle_settings_win_over_the_profiles() {
        let files = film();
        let always = profile("en", Some("always"));
        let theirs = SummaryChoice {
            auto_context: Some(&always),
            ..auto(&files)
        };
        assert_eq!(values(&theirs)[2], "Auto · English · SRT");
        assert_eq!(subtitle_launch_index(&theirs), Some(0));
        let own = SummaryChoice {
            effective_subtitle_mode: Some("off"),
            ..theirs
        };
        assert_eq!(values(&own)[2], "Auto · None");
        assert_eq!(subtitle_launch_index(&own), Some(-1));
    }

    #[test]
    fn profile_subtitle_fallback_is_used_when_the_server_does_not_supply_effective_fields() {
        // English audio needs no English subtitles, and the file has no forced ones.
        let english = AutoContext {
            show_forced: true,
            ..profile("en", Some("auto"))
        };
        let files = film();
        let choice = SummaryChoice {
            automatic_audio_ordinal: Some(0),
            auto_context: Some(&english),
            ..auto(&files)
        };
        assert_eq!(values(&choice)[2], "Auto · None");
    }

    #[test]
    fn unknown_audio_prevents_an_unfounded_subtitle_auto_preview() {
        let files = film();
        let known = SummaryChoice {
            effective_subtitle_mode: Some("off"),
            ..auto(&files)
        };
        let unknown = SummaryChoice {
            automatic_audio_known: false,
            ..known
        };
        // The only track, though nothing says that Auto takes it.
        assert_eq!(values(&unknown)[2], "English · SRT");
        assert_eq!(subtitle_launch_index(&unknown), None);
        assert_eq!(values(&known)[2], "Auto · None");
        let picked = SummaryChoice {
            audio_index: Some(0),
            ..unknown
        };
        assert_eq!(values(&picked)[2], "Auto · None");
        assert_eq!(subtitle_launch_index(&picked), Some(-1));
    }

    /// The line of a film that has this file, for a viewer who always wants Spanish subtitles.
    fn line(file: Value, is_viewer_known: bool, subtitle_index: Option<i32>) -> String {
        let files = files(json!([file]));
        let spanish = profile("es", Some("always"));
        let choice = SummaryChoice {
            automatic_audio_known: is_viewer_known,
            auto_context: is_viewer_known.then_some(&spanish),
            subtitle_index,
            ..auto(&files)
        };
        summary(&choice).unwrap().details_line()
    }

    #[test]
    fn the_details_line_keeps_its_wording_and_order() {
        for (file, expected) in [
            (
                json!({ "resolution": "1080p", "audio_tracks": [{ "language": "es", "channels": 6 }] }),
                "Spanish 5.1 · Subtitles off · HD",
            ),
            (
                json!({ "resolution": "2160p", "audio_tracks": [{ "language": "en", "channels": 6 }],
                    "subtitle_tracks": [{ "language": "es", "codec": "srt" }] }),
                "English 5.1 · Subtitles Spanish · 4K",
            ),
            (
                json!({ "audio_tracks": [{ "language": "es", "channels": 6 }] }),
                "Spanish 5.1 · Subtitles off",
            ),
            (
                json!({ "audio_tracks": [{ "channels": 6 }] }),
                "5.1 · Subtitles off",
            ),
            (
                json!({ "audio_tracks": [{ "language": "es" }] }),
                "Spanish · Subtitles off",
            ),
            (
                json!({ "audio_tracks": [{ "layout": " " }] }),
                "Subtitles off",
            ),
        ] {
            assert_eq!(line(file, true, None), expected);
        }
    }

    #[test]
    fn unknown_parts_are_left_out_without_empty_separators() {
        // Neither track has a language.
        let mut file = json!({ "resolution": "1080p", "audio_tracks": [{ "channels": 6 }], "subtitle_tracks": [{ "codec": "srt" }] });
        assert_eq!(line(file.clone(), true, Some(0)), "5.1 · HD");
        // The viewer's settings, which the tracks go by, are still to be read.
        assert_eq!(line(file.clone(), false, None), "HD");
        file["resolution"] = json!(" ");
        assert_eq!(line(file.clone(), true, Some(0)), "5.1");
        assert_eq!(line(file, false, None), "");
    }

    #[test]
    fn quality_names_hd_from_720_lines_and_4k_from_2160() {
        for (height, quality) in [(2160, "4K"), (1080, "HD"), (720, "HD"), (719, ""), (0, "")] {
            let file = json!({ "video_tracks": [{ "height": height }] });
            assert_eq!(line(file, false, None), quality, "{height}");
        }
        assert_eq!(line(json!({ "resolution": "480p" }), false, None), "");
    }

    #[test]
    fn no_file_has_no_values() {
        assert_eq!(summary(&auto(&[])), None);
        assert_eq!(subtitle_launch_index(&auto(&[])), None);
    }
}
