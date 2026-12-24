//! The Detail page's and the player's Version, Audio, Subtitles and Edition menus
//! (src/Bale.Core/Detail/PlaybackFormatting.Options.cs, TvPlaybackSelectorRow.kt).

use serde::{Deserialize, Serialize};

use super::audio_title::useful_audio_title;
use super::track_labels::{
    audio_layout, is_forced, is_unplayable_subtitle, meaningful_subtitle_title,
    normalized_audio_codec, normalized_subtitle_codec, numbered_track, title_is_hearing_impaired,
};
use super::version_labels::{detail_label, join_tokens, short_label};
use super::{Edition, SelectArgs, VersionChoice, playback_editions};
use crate::dotnet::{eq_ignore_case, lower, non_empty, ordinal_cmp, ordinal_ignore_case_cmp};
use crate::language::{display_name, subtitle_language_key};
use crate::models::{AudioTrack, FileVersion, VersionSubtitleTrack};
use crate::track_preferences::combined_subtitle_selection_indexes;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectorKind {
    Version,
    Audio,
    Subtitles,
    Edition,
}

/// What a menu's rows depend on: the shown file, and the tracks picked on it. No pick is Auto.
#[derive(Clone, Copy, Debug)]
pub struct MenuChoice<'a> {
    pub version: VersionChoice<'a>,
    /// An ordinal into the file's audio tracks.
    pub audio_index: Option<i32>,
    /// A combined external-first index; -1 is Off.
    pub subtitle_index: Option<i32>,
    pub preferred_subtitle_language: Option<&'a str>,
}

/// [`MenuChoice`] as C# writes it.
#[derive(Deserialize)]
pub struct SelectorArgs {
    kind: SelectorKind,
    select: SelectArgs,
    audio_index: Option<i32>,
    subtitle_index: Option<i32>,
    preferred_subtitle_language: Option<String>,
}

impl SelectorArgs {
    pub fn menu(&self) -> SelectorMenu {
        let choice = MenuChoice {
            version: self.select.choice(),
            audio_index: self.audio_index,
            subtitle_index: self.subtitle_index,
            preferred_subtitle_language: self.preferred_subtitle_language.as_deref(),
        };
        selector_menu(self.kind, &choice)
    }
}

/// C#'s `PlaybackSelectorOption`.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct SelectorOption {
    title: String,
    detail: String,
    is_selected: bool,
    file_id: Option<String>,
    track_index: Option<i32>,
    edition_id: Option<String>,
    is_enabled: bool,
}

impl SelectorOption {
    fn new(title: impl Into<String>, detail: impl Into<String>, is_selected: bool) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            is_selected,
            is_enabled: true,
            ..Default::default()
        }
    }
}

/// A menu's rows and whether the page offers it.
#[derive(Serialize)]
pub struct SelectorMenu {
    pub interactive: bool,
    pub options: Vec<SelectorOption>,
}

pub fn selector_menu(kind: SelectorKind, choice: &MenuChoice) -> SelectorMenu {
    let page = Page::new(&choice.version);
    let states = page.states();
    let (interactive, options) = match kind {
        SelectorKind::Edition => (states.edition, edition_options(&page)),
        SelectorKind::Version => (states.version, version_options(&page)),
        SelectorKind::Audio => (states.audio, audio_options(&page, choice)),
        SelectorKind::Subtitles => (states.subtitles, subtitle_options(&page, choice)),
    };
    SelectorMenu {
        interactive,
        options,
    }
}

/// Which selectors can open, and the current edition's name.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct SelectorStates {
    pub version: bool,
    pub audio: bool,
    pub subtitles: bool,
    pub edition: bool,
    pub edition_label: Option<String>,
}

pub fn selector_states(choice: &VersionChoice) -> SelectorStates {
    Page::new(choice).states()
}

/// The running player's Audio or Subtitles rows: the page's without Auto, since a pick there names a track, or Off.
pub fn track_options(kind: SelectorKind, choice: &MenuChoice) -> Vec<SelectorOption> {
    let mut options = selector_menu(kind, choice).options;
    options.retain(|option| option.track_index.is_some());
    for off in options.iter_mut().filter(|row| row.track_index == Some(-1)) {
        // The page's "Start without subtitles" describes a start.
        "No subtitles".clone_into(&mut off.detail);
    }
    options
}

/// What every menu starts from: the shown version, the editions and the current one among them.
struct Page<'a> {
    choice: VersionChoice<'a>,
    version: Option<&'a FileVersion>,
    editions: Vec<Edition>,
}

impl<'a> Page<'a> {
    fn new(choice: &VersionChoice<'a>) -> Self {
        Self {
            choice: *choice,
            version: choice.version(),
            editions: playback_editions(choice.versions, choice.variants),
        }
    }

    fn current_edition(&self) -> Option<&Edition> {
        let file_id = self.version.and_then(|version| version.file_id.as_ref());
        self.editions
            .iter()
            .find(|edition| file_id.is_some_and(|id| edition.file_ids.contains(id)))
            .or(self.editions.first())
    }

    /// TvPlaybackSelectorRow.kt scopes Version choices to the current edition when Edition shows.
    fn scoped_versions(&self) -> Vec<&'a FileVersion> {
        let versions = self.choice.versions;
        match self.current_edition() {
            Some(edition) if self.editions.len() > 1 => edition
                .versions
                .iter()
                .map(|&index| &versions[index])
                .collect(),
            _ => versions.iter().collect(),
        }
    }

    /// Version, Audio and Subtitles remain focusable even when non-interactive; Edition appears only with distinct
    /// edition choices. Version counts edition-scoped files, not the global Auto row. Matches TvPlaybackSelectorRow.kt's
    /// TvPlaybackActionSelectors, not its older interactivity comment.
    fn states(&self) -> SelectorStates {
        let Some(version) = self.version else {
            return SelectorStates::default();
        };
        SelectorStates {
            version: self.scoped_versions().len() > 1,
            audio: version
                .audio_tracks
                .as_ref()
                .is_some_and(|tracks| !tracks.is_empty()),
            subtitles: true,
            edition: self.editions.len() > 1,
            edition_label: self.current_edition().map(|edition| edition.label.clone()),
        }
    }
}

/// TvPlaybackSelectorRow.kt: each row's detail is the file Version Auto picks in that edition.
fn edition_options(page: &Page) -> Vec<SelectorOption> {
    let current = page.current_edition().map(|edition| &edition.id);
    let option = |edition: &Edition| {
        let auto = VersionChoice {
            file_id: None,
            edition_id: Some(&edition.id),
            ..page.choice
        };
        let detail = auto.version().map(short_label).unwrap_or_default();
        SelectorOption {
            edition_id: Some(edition.id.clone()),
            ..SelectorOption::new(&edition.label, detail, Some(&edition.id) == current)
        }
    };
    page.editions.iter().map(option).collect()
}

/// TvPlaybackSelectorRow.kt: Auto picks inside the current edition, so it is always offered.
fn version_options(page: &Page) -> Vec<SelectorOption> {
    let selected = page.choice.file_id;
    let auto = SelectorOption::new("Auto", "Best match for this device", selected.is_none());
    let files = page
        .scoped_versions()
        .into_iter()
        .map(|file| SelectorOption {
            file_id: file.file_id.clone(),
            ..SelectorOption::new(
                short_label(file),
                detail_label(file),
                file.file_id.as_deref() == selected,
            )
        });
    std::iter::once(auto).chain(files).collect()
}

fn audio_options(page: &Page, choice: &MenuChoice) -> Vec<SelectorOption> {
    let selected = choice.audio_index;
    let auto = SelectorOption::new(
        "Auto",
        "Use your Playback audio preference",
        selected.is_none(),
    );
    let tracks = page
        .version
        .and_then(|version| version.audio_tracks.as_deref());
    let effective = page
        .version
        .and_then(|version| version.effective_audio_track_index);
    let rows = tracks
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(ordinal, track)| {
            let index = ordinal as i32;
            let preferred = effective == Some(i64::from(index));
            let (title, detail) = audio_row(track, ordinal, preferred);
            SelectorOption {
                track_index: Some(index),
                ..SelectorOption::new(title, detail, selected == Some(index))
            }
        });
    std::iter::once(auto).chain(rows).collect()
}

fn audio_row(track: &AudioTrack, ordinal: usize, preferred: bool) -> (String, String) {
    let own_title = useful_audio_title(track);
    let title = display_name(track.language.as_deref())
        .or_else(|| own_title.clone())
        .unwrap_or_else(|| numbered_track(ordinal));
    let layout = audio_layout(track, true);
    // An own title of "Atmos" says nothing the layout "Atmos" doesn't.
    let adds = |own: &String| *own != title && !eq_ignore_case(layout.as_deref(), own);
    let detail = join_tokens([
        own_title.filter(adds),
        normalized_audio_codec(track.codec.as_deref()),
        layout,
        badge(track.default == Some(true), "Default"),
        badge(preferred, "Preferred"),
    ]);
    (title, detail)
}

fn subtitle_options(page: &Page, choice: &MenuChoice) -> Vec<SelectorOption> {
    let selected = choice.subtitle_index;
    let auto = SelectorOption::new("Auto", "Use your subtitle preferences", selected.is_none());
    let off = SelectorOption {
        track_index: Some(-1),
        ..SelectorOption::new("Off", "Start without subtitles", selected == Some(-1))
    };
    let tracks = page
        .version
        .and_then(|version| version.subtitle_tracks.as_deref());
    let tracks = tracks.unwrap_or_default();
    let combined = combined_subtitle_selection_indexes(tracks);
    let preferred = subtitle_language_key(choice.preferred_subtitle_language);
    let rows = subtitle_order(tracks, preferred.as_deref())
        .into_iter()
        .map(|i| {
            let track = &tracks[i];
            let title = display_name(track.language.as_deref())
                .or_else(|| meaningful_subtitle_title(track))
                .unwrap_or_else(|| numbered_track(i));
            let playable = !is_unplayable_subtitle(track);
            // strings.xml subtitle_track_unsupported_format (Android 461240c6d). The row stays, so combined indexes
            // keep their places.
            let detail = if playable {
                subtitle_detail(track)
            } else {
                "Unsupported format".to_owned()
            };
            SelectorOption {
                track_index: Some(combined[i]),
                is_enabled: playable,
                ..SelectorOption::new(title, detail, selected == Some(combined[i]))
            }
        });
    [auto, off].into_iter().chain(rows).collect()
}

/// TvPlaybackFormatting.kt: preferred language, alphabetical language groups (unknown last), text format,
/// full/forced/SDH, Default, then stable catalog order. Never sort the identities.
fn subtitle_order(tracks: &[VersionSubtitleTrack], preferred: Option<&str>) -> Vec<usize> {
    struct SortKey {
        group: u8,
        name: Option<String>,
        language: Option<String>,
        rest: (u8, u8, bool),
    }
    let key = |track: &VersionSubtitleTrack| {
        let language = subtitle_language_key(track.language.as_deref());
        let purpose = if title_is_hearing_impaired(track) {
            2
        } else {
            u8::from(track.forced == Some(true))
        };
        SortKey {
            group: match language.as_deref() {
                None => 2,
                known if known == preferred => 0,
                _ => 1,
            },
            name: display_name(language.as_deref()),
            language,
            rest: (
                subtitle_format_rank(track.codec.as_deref()),
                purpose,
                track.default != Some(true),
            ),
        }
    };
    let mut ordered: Vec<(SortKey, usize)> = tracks.iter().map(key).zip(0..).collect();
    ordered.sort_by(|(a, _), (b, _)| {
        a.group
            .cmp(&b.group)
            .then_with(|| ordinal_ignore_case_cmp(a.name.as_deref(), b.name.as_deref()))
            .then_with(|| ordinal_cmp(a.language.as_deref(), b.language.as_deref()))
            .then_with(|| a.rest.cmp(&b.rest))
    });
    ordered.into_iter().map(|(_, i)| i).collect()
}

fn subtitle_detail(track: &VersionSubtitleTrack) -> String {
    join_tokens([
        meaningful_subtitle_title(track),
        normalized_subtitle_codec(track.codec.as_deref()),
        badge(is_forced(track), "Forced"),
        badge(title_is_hearing_impaired(track), "SDH"),
        badge(track.default == Some(true), "Default"),
        badge(track.external == Some(true), "External"),
    ])
}

fn badge(shown: bool, text: &str) -> Option<String> {
    shown.then(|| text.to_owned())
}

fn subtitle_format_rank(codec: Option<&str>) -> u8 {
    let value = non_empty(codec).map(lower).unwrap_or_default();
    let has = |needle: &str| value.contains(needle);
    if value == "srt" || has("subrip") {
        0
    } else if has("ass") {
        1
    } else if has("ssa") {
        2
    } else if value == "vtt" || has("webvtt") {
        3
    } else if has("mov_text") || has("movtext") || has("tx3g") {
        4
    } else if has("pgs") || has("hdmv") {
        5
    } else if has("dvd") || has("vobsub") || has("dvb") {
        6
    } else {
        7
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn menu(kind: &str, select: Value, extra: Value) -> SelectorMenu {
        let mut args = json!({ "kind": kind, "select": select, "audio_index": null, "subtitle_index": null,
            "preferred_subtitle_language": null });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let args: SelectorArgs = serde_json::from_value(args).unwrap();
        args.menu()
    }

    fn titles(menu: &SelectorMenu) -> Vec<&str> {
        menu.options
            .iter()
            .map(|option| option.title.as_str())
            .collect()
    }

    #[test]
    fn subtitles_sort_by_preference_then_name_then_format() {
        let tracks = json!([{ "codec": "srt" }, { "language": "fr", "codec": "srt" }, { "language": "en", "codec": "pgs" },
            { "language": "en", "codec": "srt", "title": "SDH" }, { "language": "en", "codec": "srt" },
            { "language": "da" }]);
        let select = json!({ "versions": [{ "file_id": "a", "subtitle_tracks": tracks }] });
        let menu = menu(
            "subtitles",
            select,
            json!({ "preferred_subtitle_language": "fre", "subtitle_index": 4 }),
        );
        assert_eq!(
            titles(&menu),
            [
                "Auto", "Off", "French", "Danish", "English", "English", "English", "Track 1"
            ]
        );
        let indexes: Vec<_> = menu
            .options
            .iter()
            .map(|option| option.track_index)
            .collect();
        assert_eq!(indexes[2..], [1, 5, 4, 3, 2, 0].map(Some));
        assert!(menu.options[4].is_selected && menu.options[5].detail == "SRT · SDH");
        assert!(!menu.options[3].is_enabled && menu.options[3].detail == "Unsupported format");
    }

    #[test]
    fn editions_show_their_auto_file_and_scope_the_versions() {
        let select = || {
            json!({ "versions": [
                { "file_id": "1", "resolution": "1080p" }, { "file_id": "2", "resolution": "720p" },
                { "file_id": "3", "resolution": "2160p", "edition_key": "imax", "edition_raw": "IMAX" }] })
        };
        let editions = menu("edition", select(), json!({}));
        assert!(editions.interactive);
        assert_eq!(titles(&editions), ["Standard", "IMAX"]);
        assert_eq!(editions.options[0].detail, "1080P");
        assert!(editions.options[0].is_selected && !editions.options[1].is_selected);
        let versions = menu("version", select(), json!({}));
        assert!(versions.interactive);
        assert_eq!(titles(&versions), ["Auto", "1080P", "720P"]);
    }

    #[test]
    fn nothing_is_interactive_without_a_version() {
        let select: SelectArgs = serde_json::from_value(json!({ "versions": [] })).unwrap();
        assert_eq!(selector_states(&select.choice()), SelectorStates::default());
        assert_eq!(
            titles(&menu("audio", json!({ "versions": [] }), json!({}))),
            ["Auto"]
        );
    }

    #[test]
    fn audio_rows_name_the_track_and_its_badges() {
        let select = json!({ "versions": [{ "file_id": "a", "effective_audio_track_index": 1, "audio_tracks": [
            { "language": "en", "codec": "truehd", "layout": "7.1", "title": "Commentary", "default": true },
            { "codec": "aac", "title": "AAC" }] }] });
        let menu = menu("audio", select, json!({ "audio_index": 0 }));
        assert_eq!(titles(&menu), ["Auto", "English", "Track 2"]);
        assert_eq!(
            menu.options[1].detail,
            "Commentary · TrueHD · 7.1 · Default"
        );
        assert_eq!(menu.options[2].detail, "AAC · Preferred");
    }
}
