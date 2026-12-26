//! The subtitle Auto shows and starts with (AutoSubtitleResolver.kt), and the pick a Version change carries over
//! (DetailPlaybackFormatting.swift).

use std::cmp::Reverse;

use serde::Deserialize;

use super::track_labels::{
    is_unplayable_subtitle, normalized_subtitle_codec, title_is_hearing_impaired,
};
use crate::dotnet::{
    contains_ignore_case, eq_ignore_case, is_blank, is_letter_or_digit, is_regex_letter_or_number,
    lower, non_empty, trim_lower,
};
use crate::language::{is_same_language_variant, subtitle_language_key};
use crate::models::{FileVersion, SubtitleTrackSignature, VersionSubtitleTrack};
use crate::track_preferences::combined_subtitle_selection_indexes;

/// What Auto goes by; without it the resolution is unknown. C# sends the viewer's own settings (`SubtitleAutoContext`),
/// and `summary` lays the title's over them.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct AutoContext {
    pub preferred_language: Option<String>,
    pub mode: Option<String>,
    pub show_forced: bool,
    /// Of the audio track that plays.
    #[serde(skip)]
    pub audio_language: Option<String>,
    /// The track that was picked for the movie or the series.
    #[serde(skip)]
    pub track_signature: Option<SubtitleTrackSignature>,
}

/// AutoSubtitleResolver.kt's catalog-only preview, including remembered series choices. Every branch
/// ranks only tracks the server can show (Android 461240c6d): an unplayable track is never picked,
/// not even as the only track or the series choice. Any variant of the wanted language will do, but among tracks of the same
/// kind the wanted one comes first (Android 2d86ddd4d): `pt-BR` before `pt-PT`.
pub fn auto_subtitle_ordinal(
    tracks: &[VersionSubtitleTrack],
    context: &AutoContext,
) -> Option<usize> {
    let mode = non_empty(context.mode.as_deref()).map_or_else(|| "auto".to_owned(), lower);
    let audio = context.audio_language.as_deref();
    let audio_language = subtitle_language_key(audio);
    let show_forced = context.show_forced;
    if mode == "off" {
        audio_language.filter(|_| show_forced)?;
        return best_forced(tracks, audio);
    }

    let signature = context.track_signature.as_ref();
    if let Some(signature) = signature
        && let Some(remembered) = (0..tracks.len())
            .filter(|&i| {
                !is_unplayable_subtitle(&tracks[i]) && matches_signature(&tracks[i], signature)
            })
            .min_by_key(|&i| !is_in_variant(&tracks[i], signature.language.as_deref()))
    {
        return Some(remembered);
    }

    let preferred = context.preferred_language.as_deref();
    if preferred.is_some() && is_blank(preferred) {
        return None;
    }
    let Some(target) = subtitle_language_key(preferred) else {
        return if mode == "always" {
            best(tracks, signature, None, |_| true)
        } else {
            None
        };
    };
    if mode == "auto" && audio_language.as_deref() == Some(&target) {
        return if show_forced {
            best_forced(tracks, preferred)
        } else {
            None
        };
    }
    best(tracks, signature, preferred, |track| speaks(track, &target)).or_else(|| {
        if show_forced {
            best_forced(tracks, None)
        } else {
            None
        }
    })
}

fn best_forced(tracks: &[VersionSubtitleTrack], language: Option<&str>) -> Option<usize> {
    let target = subtitle_language_key(language);
    best(tracks, None, language, |track| {
        track.forced == Some(true) && target.as_deref().is_none_or(|target| speaks(track, target))
    })
}

/// AutoSubtitleResolver.kt ranks the remembered subtitle role first, then the other remembered
/// traits. Without a remembered role, dialogue comes first. `language` is the wanted tag, with its region.
fn best(
    tracks: &[VersionSubtitleTrack],
    remembered: Option<&SubtitleTrackSignature>,
    language: Option<&str>,
    candidate: impl Fn(&VersionSubtitleTrack) -> bool,
) -> Option<usize> {
    let commentary =
        remembered.is_some_and(|signature| label_is_commentary(signature.label.as_deref()));
    (0..tracks.len())
        .filter(|&i| candidate(&tracks[i]) && !is_unplayable_subtitle(&tracks[i]))
        .min_by_key(|&i| {
            let track = &tracks[i];
            (
                is_commentary(track) != commentary,
                Reverse(remembered.map_or(0, |signature| signature_score(track, signature))),
                needs_burn_in(track),
                track.forced == Some(true),
                is_hearing_impaired(track),
                !is_in_variant(track, language),
                track.external == Some(true),
            )
        })
}

fn is_in_variant(track: &VersionSubtitleTrack, language: Option<&str>) -> bool {
    is_same_language_variant(track.language.as_deref(), language)
}

fn is_commentary(track: &VersionSubtitleTrack) -> bool {
    label_is_commentary(track.title.as_deref())
        || label_is_commentary(track.embedded_title.as_deref())
}

fn label_is_commentary(label: Option<&str>) -> bool {
    lower(label.unwrap_or_default())
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            word.strip_prefix("comment")
                .is_some_and(|suffix| suffix.starts_with(|c: char| c.is_ascii_lowercase()))
        })
}

fn speaks(track: &VersionSubtitleTrack, language: &str) -> bool {
    subtitle_language_key(track.language.as_deref()).as_deref() == Some(language)
}

fn needs_burn_in(track: &VersionSubtitleTrack) -> bool {
    let codec = track.codec.as_deref().unwrap_or_default();
    let token = lower(
        &codec
            .chars()
            .filter(|&c| is_letter_or_digit(c))
            .collect::<String>(),
    );
    if token.contains("pgs") {
        return track.external == Some(true);
    }
    ["vobsub", "dvdsubtitle", "dvbsub"]
        .iter()
        .any(|name| token.contains(name))
}

// The resolver honors the explicit flag too; the rendered badge uses the title only.
fn is_hearing_impaired(track: &VersionSubtitleTrack) -> bool {
    track.hearing_impaired == Some(true) || title_is_hearing_impaired(track)
}

fn normalize(value: Option<&str>) -> String {
    trim_lower(value).unwrap_or_default()
}

fn same_text(a: Option<&str>, b: Option<&str>) -> bool {
    normalize(a) == normalize(b)
}

fn same_source(track: &VersionSubtitleTrack, signature: &SubtitleTrackSignature) -> bool {
    let source = if track.external == Some(true) {
        "external"
    } else {
        "embedded"
    };
    normalize(signature.source.as_deref()) == source
}

fn matches_signature(track: &VersionSubtitleTrack, signature: &SubtitleTrackSignature) -> bool {
    let language = signature.language.as_deref();
    is_commentary(track) == label_is_commentary(signature.label.as_deref())
        && same_source(track, signature)
        && (same_text(language, track.language.as_deref())
            || subtitle_language_key(language).is_some_and(|language| speaks(track, &language)))
        && same_text(signature.codec.as_deref(), track.codec.as_deref())
        && (normalize(signature.label.as_deref()).is_empty()
            || same_text(signature.label.as_deref(), track.title.as_deref()))
        && (signature.forced == Some(true)) == (track.forced == Some(true))
        && (signature.hearing_impaired == Some(true)) == is_hearing_impaired(track)
}

fn signature_score(track: &VersionSubtitleTrack, signature: &SubtitleTrackSignature) -> i32 {
    let forced = (signature.forced == Some(true)) == (track.forced == Some(true));
    let impaired = (signature.hearing_impaired == Some(true)) == is_hearing_impaired(track);
    let codec = same_text(signature.codec.as_deref(), track.codec.as_deref());
    let label = same_text(signature.label.as_deref(), track.title.as_deref());
    4 * i32::from(same_source(track, signature))
        + 2 * (i32::from(forced) + i32::from(impaired))
        + i32::from(codec)
        + i32::from(label)
}

/// DetailPlaybackFormatting.swift subtitleIndexAfterVersionPick (Apple 417508d9; owner, 2026-11-18, a deliberate
/// deviation from Android's onVersionSelected, which clears the pick): the subtitle to keep when a Version or
/// Edition pick moves the page from `previous` to `next`. Off (-1) carries over, and so does any pick when the file
/// stays. A track index names a stream of one file, so a picked track becomes the next file's track in the same
/// language with the same forced and SDH flags, the same variant (zh-Hant, zh-TW) before the same primary language,
/// preferring the same title, then the same format (a PGS pick stays PGS, as the server's
/// resolveDesiredSubtitleV3 does; Apple ignores the format); with none, Auto. A track tagged "und" or untagged identifies no track. Every stored
/// Bale pick is the viewer's own (Auto is never seeded with an index), so Apple's reseed-from-preference branch for
/// unpicked seeds has no counterpart here.
pub fn subtitle_index_after_version_pick(
    index: i32,
    previous: Option<&FileVersion>,
    next: Option<&FileVersion>,
) -> Option<i32> {
    let file_id = |version: Option<&FileVersion>| version.and_then(|v| v.file_id.clone());
    if index < 0 || file_id(previous) == file_id(next) {
        return Some(index);
    }
    let before = subtitle_tracks(previous);
    let ordinal = combined_subtitle_selection_indexes(before)
        .iter()
        .position(|&combined| combined == index)?;
    let tracks = subtitle_tracks(next);
    let carried = carried_track(&before[ordinal], tracks)?;
    Some(combined_subtitle_selection_indexes(tracks)[carried])
}

fn subtitle_tracks(version: Option<&FileVersion>) -> &[VersionSubtitleTrack] {
    version
        .and_then(|version| version.subtitle_tracks.as_deref())
        .unwrap_or_default()
}

/// The track in `tracks` that stands for `picked`, a track of another file.
fn carried_track(picked: &VersionSubtitleTrack, tracks: &[VersionSubtitleTrack]) -> Option<usize> {
    // "und" names no language, so it identifies no track (TrackSelectionPersistence.swift taggedLanguage).
    let language = subtitle_language_key(picked.language.as_deref())?;
    let same_language: Vec<usize> = (0..tracks.len())
        .filter(|&i| {
            let track = &tracks[i];
            !is_unplayable_subtitle(track)
                && speaks(track, &language)
                && carried_forced(track) == carried_forced(picked)
                && carried_hearing_impaired(track) == carried_hearing_impaired(picked)
        })
        .collect();
    // The same variant (zh-Hant) before the same primary language (zh-Hans), as the player's resolver ranks them.
    let same_variant: Vec<usize> = same_language
        .iter()
        .copied()
        .filter(|&i| is_in_variant(&tracks[i], picked.language.as_deref()))
        .collect();
    let mut matches = if same_variant.is_empty() {
        same_language
    } else {
        same_variant
    };
    // Among equals the picked format comes first; the sort is stable, so file order still decides the rest.
    let format = |track: &VersionSubtitleTrack| normalized_subtitle_codec(track.codec.as_deref());
    let wanted_format = format(picked);
    matches.sort_by_key(|&i| format(&tracks[i]) != wanted_format);
    let titled = |test: &dyn Fn(&str) -> bool| {
        matches
            .iter()
            .copied()
            .find(|&i| carried_title(&tracks[i]).is_some_and(test))
    };
    carried_title(picked)
        .and_then(|wanted| {
            // "Latin American" and "Spanish (Latin American)" name the same track.
            titled(&|title| eq_ignore_case(Some(title), wanted)).or_else(|| {
                titled(&|title| {
                    contains_ignore_case(Some(title), wanted)
                        || contains_ignore_case(Some(wanted), title)
                })
            })
        })
        .or_else(|| matches.first().copied())
}

// DetailPlaybackFormatting.swift isForced / isHearingImpaired, over nonEmpty(title) ?? nonEmpty(embeddedTitle): a
// blank title leaves the embedded one to name the variant (Apple reads the blank title there).
fn carried_forced(track: &VersionSubtitleTrack) -> bool {
    track.forced == Some(true) || contains_ignore_case(carried_title(track), "forced")
}

fn carried_hearing_impaired(track: &VersionSubtitleTrack) -> bool {
    if track.hearing_impaired == Some(true) {
        return true;
    }
    // SubtitleAutoResolver.titleIndicatesHearingImpaired.
    let title = lower(carried_title(track).unwrap_or_default());
    title.contains("hearing impaired")
        || title.contains("closed caption")
        || title
            .split(|c| !is_regex_letter_or_number(c))
            .any(|token| token == "cc" || token == "sdh")
}

fn carried_title(track: &VersionSubtitleTrack) -> Option<&str> {
    non_empty(track.title.as_deref()).or_else(|| non_empty(track.embedded_title.as_deref()))
}

#[cfg(test)]
mod tests;
