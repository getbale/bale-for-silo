//! Audio and subtitle track preference matching for Detail and the player.
//!
//! Ported from `src/Bale.Core/Detail/PlaybackTrackChoices.cs`,
//! `src/Bale.Core/Detail/PlaybackTrackChoices.Audio.cs` and
//! `src/Bale.Core/Playback/PlayerTrackPreferences.cs` (docs/rust-port.md, slice 3).
//!
//! One module serves both Detail and the player while preserving each path's current behaviour:
//! - Owner key: Detail falls back to `content_id` whenever `series_id` is blank; the player
//!   requires `type == "episode"` (with non-blank `series_id`, never falling back to `content_id`)
//!   or `type == "movie"` (with non-blank Detail owner key).
//! - Audio bounds: Detail indexes `audio_tracks[ordinal]` directly; the player returns `None` when
//!   out of range or `audio_tracks` is absent.
//! - Subtitle identification: Detail treats `-1` as Off and maps `selection_index` via combined
//!   external-first indexes; the player treats any negative index as Off and matches non-Off
//!   subtitles through the plan's subtitle inventory (embedded by container stream index, external
//!   by its position among externals when language and codec agree).

use serde::{Deserialize, Serialize};

use crate::dotnet::{eq_ignore_case, is_blank, lower, non_empty, trim_lower};
use crate::language::subtitle_language_key;
use crate::models::{
    AudioPreferenceUpdate, AudioTrack, AudioTrackSignature, FileVersion, PlaybackPlan,
    SubtitleInventoryItem, SubtitlePreferenceUpdate, SubtitleTrackSignature, TrackIdentity,
    VersionSubtitleTrack,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerTrackKind {
    Audio,
    Subtitle,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PlayerTrackPick {
    pub kind: PlayerTrackKind,
    pub index: i32,
    pub file_id: String,
}

impl PlayerTrackPick {
    /// The track id its replan names (`silo-server tracks_v3.go TrackIDV3`).
    pub fn track_id(&self) -> String {
        let kind = match self.kind {
            PlayerTrackKind::Audio => "audio",
            PlayerTrackKind::Subtitle => "subtitle",
        };
        format!("file:{}:{}:{}", self.file_id, kind, self.index)
    }

    pub fn is_off(&self) -> bool {
        self.kind == PlayerTrackKind::Subtitle && self.index < 0
    }
}

/// Whose track preferences the player's picks are, and the files they are made on.
#[derive(Debug, Clone, Copy)]
pub struct PlayedTitle<'a> {
    /// See [`player_owner_id`].
    pub owner_id: Option<&'a str>,
    pub versions: &'a [FileVersion],
}

/// What remembers a track for a movie or a series: PUT /api/v2/audio-prefs/{owner_id} or subtitle-prefs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrackPreferenceWrite {
    pub owner_id: String,
    pub kind: PlayerTrackKind,
    pub body: TrackChoice,
}

/// The body of such a write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum TrackChoice {
    Audio(AudioPreferenceUpdate),
    Subtitle(SubtitlePreferenceUpdate),
}

impl TrackPreferenceWrite {
    fn new(owner_id: &str, body: TrackChoice) -> Self {
        Self {
            owner_id: owner_id.to_owned(),
            kind: match body {
                TrackChoice::Audio(_) => PlayerTrackKind::Audio,
                TrackChoice::Subtitle(_) => PlayerTrackKind::Subtitle,
            },
            body,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayerTrackPlayed {
    pub kind: PlayerTrackKind,
    pub write: Option<TrackPreferenceWrite>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlayerTrackSettleResult {
    pub clear_audio: bool,
    pub clear_subtitle: bool,
    pub played: Vec<PlayerTrackPlayed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PlayerTrackChoiceReturn {
    pub owner_id: String,
    pub audio: bool,
    pub subtitle: bool,
}

/// Detail's owner key (`PlaybackTrackChoices.OwnerId`): `series_id` when non-blank, else
/// `content_id`.
pub fn detail_owner_id(series_id: Option<&str>, content_id: &str) -> String {
    if !is_blank(series_id) {
        series_id.unwrap_or_default().to_owned()
    } else {
        content_id.to_owned()
    }
}

/// The item a player pick is remembered under (`TvPlayerViewModel.kt trackChoiceKey`): an
/// episode's series, a movie itself, as a Detail pick is (`TvItemDetailViewModel.kt`: movies and
/// episodes only). `None` for an episode whose series is unknown and for anything else.
pub fn player_owner_id(
    item_type: Option<&str>,
    series_id: Option<&str>,
    content_id: &str,
) -> Option<String> {
    if item_type == Some("episode") {
        return (!is_blank(series_id)).then(|| series_id.unwrap_or_default().to_owned());
    }
    if item_type != Some("movie") {
        return None;
    }
    let owner = detail_owner_id(series_id, content_id);
    (!owner.trim().is_empty()).then_some(owner)
}

/// External-first combined subtitle selection indexes (`PlaybackFormatting.CombinedSubtitleSelectionIndexes`).
pub fn combined_subtitle_selection_indexes(tracks: &[VersionSubtitleTrack]) -> Vec<i32> {
    let external_count = tracks
        .iter()
        .filter(|track| track.external == Some(true))
        .count() as i32;
    let mut externals_seen = 0i32;
    let mut embedded_seen = 0i32;
    tracks
        .iter()
        .map(|track| {
            if track.external == Some(true) {
                let idx = externals_seen;
                externals_seen += 1;
                idx
            } else {
                let idx = external_count + embedded_seen;
                embedded_seen += 1;
                idx
            }
        })
        .collect()
}

/// `PlaybackTrackChoices.Audio(version, ordinal)`.
pub fn audio_choice(version: &FileVersion, ordinal: i32) -> Option<AudioPreferenceUpdate> {
    let tracks = version.audio_tracks.as_deref()?;
    let index = usize::try_from(ordinal).ok()?;
    let track = tracks.get(index)?;
    let signature = AudioTrackSignature {
        language: clean_owned(track.language.as_deref()),
        title: clean_owned(track.title.as_deref()),
        embedded_title: clean_owned(track.embedded_title.as_deref()),
        codec: clean_owned(track.codec.as_deref()),
        layout: clean_owned(track.layout.as_deref()),
        channels: track.channels.filter(|&c| c > 0),
        // Default is intentionally absent: it is not part of Android's signature match.
    };
    let empty_signature = signature.language.is_none()
        && signature.title.is_none()
        && signature.embedded_title.is_none()
        && signature.codec.is_none()
        && signature.layout.is_none()
        && signature.channels.is_none();
    Some(AudioPreferenceUpdate {
        audio_track_index: Some(i64::from(ordinal)),
        audio_language: server_language_tag(track.language.as_deref()),
        // SeriesAudioChoice.kt omits an empty signature rather than pinning an empty match.
        track_signature: (!empty_signature).then_some(signature),
    })
}

/// `PlaybackTrackChoices.SubtitleOff()`.
pub fn subtitle_off() -> SubtitlePreferenceUpdate {
    SubtitlePreferenceUpdate {
        subtitle_language: Some(String::new()),
        subtitle_track_index: Some(-1),
        subtitle_mode: Some("off".to_owned()),
        track_signature: None,
    }
}

/// `PlaybackTrackChoices.Subtitle(version, selectionIndex)`.
pub fn subtitle_choice(
    version: &FileVersion,
    selection_index: i32,
) -> Option<SubtitlePreferenceUpdate> {
    if selection_index == -1 {
        return Some(subtitle_off());
    }
    let tracks = version.subtitle_tracks.as_deref()?;
    let combined = combined_subtitle_selection_indexes(tracks);
    let ordinal = combined.iter().position(|&idx| idx == selection_index)?;
    let track = &tracks[ordinal];
    Some(SubtitlePreferenceUpdate {
        subtitle_language: Some(server_language_tag(track.language.as_deref()).unwrap_or_default()),
        subtitle_track_index: Some(i64::from(selection_index)),
        subtitle_mode: Some("always".to_owned()),
        track_signature: Some(SubtitleTrackSignature {
            source: Some(
                if track.external == Some(true) {
                    "external"
                } else {
                    "embedded"
                }
                .to_owned(),
            ),
            language: clean_owned(track.language.as_deref()),
            codec: clean_owned(track.codec.as_deref()),
            label: clean_owned(track.title.as_deref()),
            forced: Some(track.forced == Some(true)),
            hearing_impaired: Some(
                track.hearing_impaired == Some(true)
                    || hearing_impaired_title(track.title.as_deref().unwrap_or("")),
            ),
        }),
        // Do not pin ShowForcedSubtitles: omitted preserves the profile/series setting.
    })
}

/// `SeriesAudioChoice.kt`'s `resolveOn`: signature, remembered ordinal while its language matches,
/// then closest language in catalog order.
pub fn resolve_audio_ordinal(choice: &AudioPreferenceUpdate, tracks: &[AudioTrack]) -> Option<i32> {
    let all: Vec<usize> = (0..tracks.len()).collect();
    let decodable: Vec<usize> = all
        .iter()
        .copied()
        .filter(|&i| {
            non_empty(tracks[i].codec.as_deref())
                .is_some_and(|codec| !eq_ignore_case(Some(codec), "unknown"))
        })
        .collect();
    let pool = if decodable.is_empty() {
        &all
    } else {
        &decodable
    };

    if let Some(signature) = choice.track_signature.as_ref() {
        let matched = pool
            .iter()
            .copied()
            .filter(|&i| matches_audio_signature(&tracks[i], signature))
            .min_by_key(|&i| {
                audio_language_rank(tracks[i].language.as_deref(), signature.language.as_deref())
            });
        if let Some(index) = matched {
            return Some(index as i32);
        }
    }

    let language = choice.audio_language.as_deref()?;
    if let Some(ordinal) = choice
        .audio_track_index
        .and_then(|value| usize::try_from(value).ok())
        && ordinal < tracks.len()
        && pool.contains(&ordinal)
        && audio_language_rank(tracks[ordinal].language.as_deref(), Some(language)) >= 0
    {
        return Some(ordinal as i32);
    }

    pool.iter()
        .copied()
        .filter(|&i| audio_language_rank(tracks[i].language.as_deref(), Some(language)) >= 0)
        .min_by_key(|&i| audio_language_rank(tracks[i].language.as_deref(), Some(language)))
        .map(|i| i as i32)
}

/// Whether `plan`'s `selected_tracks` play `pick` (`trackPrefs.bs plays`): that track of the file
/// it was picked on, by id when the plan names one, else by index; for Off, no subtitle at all.
pub fn player_plays(
    pick: &PlayerTrackPick,
    plan: &PlaybackPlan,
    requested_file_id: Option<&str>,
) -> bool {
    if pick.is_off() {
        return !names(
            plan.selected_tracks
                .as_ref()
                .and_then(|s| s.subtitle.as_ref()),
        );
    }
    // The same ordinal of another file is another track.
    if playing_file_id(plan, requested_file_id) != Some(pick.file_id.as_str()) {
        return false;
    }
    let selected = match pick.kind {
        PlayerTrackKind::Audio => plan.selected_tracks.as_ref().and_then(|s| s.audio.as_ref()),
        PlayerTrackKind::Subtitle => plan
            .selected_tracks
            .as_ref()
            .and_then(|s| s.subtitle.as_ref()),
    };
    let Some(selected) = selected.filter(|s| names(Some(s))) else {
        return false;
    };
    match selected.id.as_deref() {
        Some(id) if !id.is_empty() => id == pick.track_id(),
        _ => selected.index == Some(i64::from(pick.index)),
    }
}

/// The write that remembers `pick`, which `plan` plays, for `title`'s series or movie.
pub fn player_write_for(
    title: PlayedTitle,
    plan: &PlaybackPlan,
    pick: &PlayerTrackPick,
    requested_file_id: Option<&str>,
) -> Option<TrackPreferenceWrite> {
    let write = |body| Some(TrackPreferenceWrite::new(title.owner_id?, body));
    if pick.is_off() {
        return write(TrackChoice::Subtitle(subtitle_off()));
    }
    let file_id = playing_file_id(plan, requested_file_id);
    let version = title
        .versions
        .iter()
        .find(|version| version.file_id.as_deref() == file_id)?;
    if pick.kind == PlayerTrackKind::Audio {
        // trackPrefs.bs audioAt: a slot without a track saves nothing.
        return write(TrackChoice::Audio(audio_choice(version, pick.index)?));
    }

    let tracks = version.subtitle_tracks.as_deref().unwrap_or(&[]);
    let ordinal = playing_subtitle_ordinal(plan, tracks)?;
    let combined = combined_subtitle_selection_indexes(tracks);
    write(TrackChoice::Subtitle(subtitle_choice(
        version,
        combined[ordinal],
    )?))
}

/// Settles waiting audio and subtitle picks against `plan`.
pub fn player_settle(
    audio: Option<&PlayerTrackPick>,
    subtitle: Option<&PlayerTrackPick>,
    title: PlayedTitle,
    plan: &PlaybackPlan,
    requested_file_id: Option<&str>,
) -> PlayerTrackSettleResult {
    let mut clear_audio = false;
    let mut clear_subtitle = false;
    let mut played = Vec::with_capacity(2);
    for pick in [audio, subtitle].into_iter().flatten() {
        if !player_plays(pick, plan, requested_file_id) {
            continue;
        }
        match pick.kind {
            PlayerTrackKind::Audio => clear_audio = true,
            PlayerTrackKind::Subtitle => clear_subtitle = true,
        }
        played.push(PlayerTrackPlayed {
            kind: pick.kind,
            write: player_write_for(title, plan, pick, requested_file_id),
        });
    }
    PlayerTrackSettleResult {
        clear_audio,
        clear_subtitle,
        played,
    }
}

/// `PlayerTrackChoiceReturn.With(pending, write)`.
pub fn choice_return_with(
    pending: Option<&PlayerTrackChoiceReturn>,
    owner_id: &str,
    kind: PlayerTrackKind,
) -> PlayerTrackChoiceReturn {
    let audio = kind == PlayerTrackKind::Audio;
    match pending {
        Some(existing) if existing.owner_id == owner_id => PlayerTrackChoiceReturn {
            owner_id: existing.owner_id.clone(),
            audio: existing.audio || audio,
            subtitle: existing.subtitle || !audio,
        },
        _ => PlayerTrackChoiceReturn {
            owner_id: owner_id.to_owned(),
            audio,
            subtitle: !audio,
        },
    }
}

fn playing_subtitle_ordinal(plan: &PlaybackPlan, tracks: &[VersionSubtitleTrack]) -> Option<usize> {
    let entry = inventory_entry(plan)?;
    let source = trim_lower(entry.source.as_deref());
    if source.as_deref() == Some("embedded") {
        let stream = entry.stream_index?;
        for (i, track) in tracks.iter().enumerate() {
            // catalog/detail.go buildVersionSubtitleTracks omits index 0 (omitempty).
            if track.external != Some(true) && track.index.unwrap_or(0) == stream {
                return Some(i);
            }
        }
        return None;
    }

    if source.as_deref() != Some("external") {
        return None;
    }
    let position = usize::try_from(entry.combined_index?).ok()?;
    let externals: Vec<usize> = (0..tracks.len())
        .filter(|&i| tracks[i].external == Some(true))
        .collect();
    let &ordinal = externals.get(position)?;
    let track = &tracks[ordinal];
    let same_language = subtitle_language_key(track.language.as_deref())
        == subtitle_language_key(entry.language.as_deref());
    let same_codec = same_trimmed_ignore_case(track.codec.as_deref(), entry.codec.as_deref());
    (same_language && same_codec).then_some(ordinal)
}

fn inventory_entry(plan: &PlaybackPlan) -> Option<&SubtitleInventoryItem> {
    let selected = plan.selected_tracks.as_ref()?.subtitle.as_ref()?;
    let inventory = plan.subtitle.as_ref()?.inventory.as_ref()?;
    for entry in inventory.iter().flatten() {
        if let (Some(sel_id), Some(ent_id)) = (selected.id.as_deref(), entry.track_id.as_deref())
            && !sel_id.is_empty()
            && !ent_id.is_empty()
        {
            if sel_id == ent_id {
                return Some(entry);
            }
        } else if let Some(index) = selected.index
            && entry.combined_index == Some(index)
        {
            return Some(entry);
        }
    }
    None
}

fn names(track: Option<&TrackIdentity>) -> bool {
    track.is_some_and(|t| {
        t.id.as_deref().is_some_and(|id| !id.is_empty()) || t.index.is_some_and(|index| index >= 0)
    })
}

fn playing_file_id<'a>(
    plan: &'a PlaybackPlan,
    requested_file_id: Option<&'a str>,
) -> Option<&'a str> {
    non_blank(
        plan.source
            .as_ref()
            .and_then(|s| s.media_file_id.as_deref()),
    )
    .or_else(|| non_blank(plan.effective_media_file_id.as_deref()))
    .or_else(|| non_blank(requested_file_id))
}

fn non_blank(value: Option<&str>) -> Option<&str> {
    value.filter(|v| !v.trim().is_empty())
}

fn matches_audio_signature(track: &AudioTrack, signature: &AudioTrackSignature) -> bool {
    let language = subtitle_language_key(track.language.as_deref());
    if language != subtitle_language_key(signature.language.as_deref()) {
        return false;
    }
    let has_other_fields = signature.title.is_some()
        || signature.embedded_title.is_some()
        || signature.codec.is_some()
        || signature.layout.is_some()
        || signature.channels.is_some();
    if !has_other_fields && (language.is_none() || signature.language.is_none()) {
        return false;
    }
    same_text(track.title.as_deref(), signature.title.as_deref())
        && same_text(
            track.embedded_title.as_deref(),
            signature.embedded_title.as_deref(),
        )
        && same_text(track.codec.as_deref(), signature.codec.as_deref())
        && same_text(track.layout.as_deref(), signature.layout.as_deref())
        && track.channels.unwrap_or(0) == signature.channels.unwrap_or(0)
}

fn audio_language_rank(candidate: Option<&str>, preferred: Option<&str>) -> i32 {
    let (Some(a), Some(b)) = (
        comparable_language_tag(candidate),
        comparable_language_tag(preferred),
    ) else {
        return -1;
    };
    if a == b {
        return 0;
    }
    if a.split('-').next() != b.split('-').next() {
        return -1;
    }
    if a.contains('-') { 2 } else { 1 }
}

fn comparable_language_tag(value: Option<&str>) -> Option<String> {
    let tag = lower(non_empty(value)?).replace('_', "-");
    let primary = subtitle_language_key(tag.split('-').next())?;
    match tag.find('-') {
        Some(separator) => Some(format!("{primary}{}", &tag[separator..])),
        None => Some(primary),
    }
}

fn same_text(a: Option<&str>, b: Option<&str>) -> bool {
    let a = non_empty(a).unwrap_or("");
    let b = non_empty(b).unwrap_or("");
    eq_ignore_case(Some(a), b)
}

fn same_trimmed_ignore_case(a: Option<&str>, b: Option<&str>) -> bool {
    match (a.map(str::trim), b.map(str::trim)) {
        (None, None) => true,
        (Some(a), Some(b)) => eq_ignore_case(Some(a), b),
        _ => false,
    }
}

fn clean_owned(value: Option<&str>) -> Option<String> {
    non_empty(value).map(str::to_owned)
}

fn server_language_tag(language: Option<&str>) -> Option<String> {
    let value = non_empty(language)?;
    if eq_ignore_case(Some(value), "und") {
        return None;
    }
    if is_language_tag(value) {
        return Some(value.to_owned());
    }
    // Older catalog scans used English names. Match Android's legacy LanguageOptions migration.
    NEUTRAL_CULTURES
        .iter()
        .find(|(english_name, _)| eq_ignore_case(Some(english_name), value))
        .map(|(_, name)| (*name).to_owned())
}

/// Matches `^[A-Za-z]{2,3}(?:[-_][0-9A-Za-z]{1,8})*$`.
fn is_language_tag(value: &str) -> bool {
    let mut parts = value.split(['-', '_']);
    let Some(first) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&first.len()) || !first.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    parts.all(|part| {
        (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

/// Matches `(?i)(^|[^a-z0-9])(cc|sdh)([^a-z0-9]|$)|closed caption|hearing[ -]impaired`
/// (`RegexOptions.IgnoreCase | RegexOptions.CultureInvariant`).
pub(crate) fn hearing_impaired_title(title: &str) -> bool {
    let lower = lower(title);
    if lower.contains("closed caption")
        || lower.contains("hearing impaired")
        || lower.contains("hearing-impaired")
    {
        return true;
    }
    let bytes = lower.as_bytes();
    for token in ["cc", "sdh"] {
        let mut start = 0;
        while let Some(pos) = lower[start..].find(token) {
            let idx = start + pos;
            let end = idx + token.len();
            let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
            let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
            if left_ok && right_ok {
                return true;
            }
            start = idx + 1;
        }
    }
    false
}

// Generated from .NET CultureInfo.GetCultures(CultureTypes.NeutralCultures) (EnglishName -> Name).
const NEUTRAL_CULTURES: &[(&str, &str)] = &[
    ("invariant language (invariant country)", ""),
    ("afrikaans", "af"),
    ("aghem", "agq"),
    ("akan", "ak"),
    ("amharic", "am"),
    ("arabic", "ar"),
    ("assamese", "as"),
    ("asu", "asa"),
    ("asturian", "ast"),
    ("azerbaijani", "az"),
    ("azerbaijani (cyrillic)", "az-Cyrl"),
    ("azerbaijani (latin)", "az-Latn"),
    ("bashkir", "ba"),
    ("basaa", "bas"),
    ("belarusian", "be"),
    ("bemba", "bem"),
    ("bena", "bez"),
    ("bulgarian", "bg"),
    ("haryanvi", "bgc"),
    ("bhojpuri", "bho"),
    ("anii", "blo"),
    ("bambara", "bm"),
    ("bangla", "bn"),
    ("tibetan", "bo"),
    ("breton", "br"),
    ("bodo", "brx"),
    ("bosnian", "bs"),
    ("bosnian (cyrillic)", "bs-Cyrl"),
    ("bosnian (latin)", "bs-Latn"),
    ("buriat", "bua"),
    ("catalan", "ca"),
    ("chakma", "ccp"),
    ("chechen", "ce"),
    ("cebuano", "ceb"),
    ("chiga", "cgg"),
    ("cherokee", "chr"),
    ("central kurdish", "ckb"),
    ("czech", "cs"),
    ("swampy cree", "csw"),
    ("chuvash", "cv"),
    ("welsh", "cy"),
    ("danish", "da"),
    ("taita", "dav"),
    ("german", "de"),
    ("zarma", "dje"),
    ("dogri", "doi"),
    ("lower sorbian", "dsb"),
    ("duala", "dua"),
    ("jola-fonyi", "dyo"),
    ("dzongkha", "dz"),
    ("embu", "ebu"),
    ("ewe", "ee"),
    ("greek", "el"),
    ("english", "en"),
    ("esperanto", "eo"),
    ("spanish", "es"),
    ("estonian", "et"),
    ("basque", "eu"),
    ("ewondo", "ewo"),
    ("persian", "fa"),
    ("fula", "ff"),
    ("fula (adlam)", "ff-Adlm"),
    ("fula (latin)", "ff-Latn"),
    ("finnish", "fi"),
    ("filipino", "fil"),
    ("faroese", "fo"),
    ("french", "fr"),
    ("friulian", "fur"),
    ("western frisian", "fy"),
    ("irish", "ga"),
    ("ga", "gaa"),
    ("scottish gaelic", "gd"),
    ("galician", "gl"),
    ("swiss german", "gsw"),
    ("gujarati", "gu"),
    ("gusii", "guz"),
    ("manx", "gv"),
    ("hausa", "ha"),
    ("hawaiian", "haw"),
    ("hebrew", "he"),
    ("hindi", "hi"),
    ("hindi (latin)", "hi-Latn"),
    ("croatian", "hr"),
    ("upper sorbian", "hsb"),
    ("hungarian", "hu"),
    ("armenian", "hy"),
    ("interlingua", "ia"),
    ("indonesian", "id"),
    ("interlingue", "ie"),
    ("igbo", "ig"),
    ("sichuan yi", "ii"),
    ("icelandic", "is"),
    ("italian", "it"),
    ("japanese", "ja"),
    ("ngomba", "jgo"),
    ("machame", "jmc"),
    ("javanese", "jv"),
    ("georgian", "ka"),
    ("kabyle", "kab"),
    ("kamba", "kam"),
    ("makonde", "kde"),
    ("kabuverdianu", "kea"),
    ("kaingang", "kgp"),
    ("koyra chiini", "khq"),
    ("kikuyu", "ki"),
    ("kazakh", "kk"),
    ("kazakh (arabic)", "kk-Arab"),
    ("kazakh (cyrillic)", "kk-Cyrl"),
    ("kako", "kkj"),
    ("kalaallisut", "kl"),
    ("kalenjin", "kln"),
    ("khmer", "km"),
    ("kannada", "kn"),
    ("korean", "ko"),
    ("konkani", "kok"),
    ("konkani (devanagari)", "kok-Deva"),
    ("konkani (latin)", "kok-Latn"),
    ("kashmiri", "ks"),
    ("kashmiri (arabic)", "ks-Arab"),
    ("kashmiri (devanagari)", "ks-Deva"),
    ("shambala", "ksb"),
    ("bafia", "ksf"),
    ("colognian", "ksh"),
    ("kurdish", "ku"),
    ("kurdish (latin)", "ku-Latn"),
    ("cornish", "kw"),
    ("kuvi", "kxv"),
    ("kuvi (devanagari)", "kxv-Deva"),
    ("kuvi (latin)", "kxv-Latn"),
    ("kuvi (odia)", "kxv-Orya"),
    ("kuvi (telugu)", "kxv-Telu"),
    ("kyrgyz", "ky"),
    ("langi", "lag"),
    ("luxembourgish", "lb"),
    ("ganda", "lg"),
    ("ligurian", "lij"),
    ("lakota", "lkt"),
    ("lombard", "lmo"),
    ("lingala", "ln"),
    ("lao", "lo"),
    ("northern luri", "lrc"),
    ("lithuanian", "lt"),
    ("luba-katanga", "lu"),
    ("luo", "luo"),
    ("luyia", "luy"),
    ("latvian", "lv"),
    ("maithili", "mai"),
    ("masai", "mas"),
    ("meru", "mer"),
    ("morisyen", "mfe"),
    ("malagasy", "mg"),
    ("makhuwa-meetto", "mgh"),
    ("metaʼ", "mgo"),
    ("māori", "mi"),
    ("macedonian", "mk"),
    ("malayalam", "ml"),
    ("mongolian", "mn"),
    ("manipuri", "mni"),
    ("manipuri (bangla)", "mni-Beng"),
    ("marathi", "mr"),
    ("malay", "ms"),
    ("maltese", "mt"),
    ("mundang", "mua"),
    ("burmese", "my"),
    ("mazanderani", "mzn"),
    ("nama", "naq"),
    ("norwegian bokmål", "nb"),
    ("north ndebele", "nd"),
    ("low german", "nds"),
    ("nepali", "ne"),
    ("dutch", "nl"),
    ("kwasio", "nmg"),
    ("norwegian nynorsk", "nn"),
    ("ngiemboon", "nnh"),
    ("norwegian", "no"),
    ("n’ko", "nqo"),
    ("northern sotho", "nso"),
    ("nuer", "nus"),
    ("nyankole", "nyn"),
    ("occitan", "oc"),
    ("oromo", "om"),
    ("odia", "or"),
    ("ossetic", "os"),
    ("punjabi", "pa"),
    ("punjabi (arabic)", "pa-Arab"),
    ("punjabi (gurmukhi)", "pa-Guru"),
    ("nigerian pidgin", "pcm"),
    ("polish", "pl"),
    ("piedmontese", "pms"),
    ("prussian", "prg"),
    ("pashto", "ps"),
    ("portuguese", "pt"),
    ("quechua", "qu"),
    ("rajasthani", "raj"),
    ("romansh", "rm"),
    ("rundi", "rn"),
    ("romanian", "ro"),
    ("rombo", "rof"),
    ("russian", "ru"),
    ("kinyarwanda", "rw"),
    ("rwa", "rwk"),
    ("sanskrit", "sa"),
    ("yakut", "sah"),
    ("samburu", "saq"),
    ("santali", "sat"),
    ("santali (ol chiki)", "sat-Olck"),
    ("sangu", "sbp"),
    ("sardinian", "sc"),
    ("sicilian", "scn"),
    ("sindhi", "sd"),
    ("sindhi (arabic)", "sd-Arab"),
    ("sindhi (devanagari)", "sd-Deva"),
    ("northern sami", "se"),
    ("sena", "seh"),
    ("koyraboro senni", "ses"),
    ("sango", "sg"),
    ("tachelhit", "shi"),
    ("tachelhit (latin)", "shi-Latn"),
    ("tachelhit (tifinagh)", "shi-Tfng"),
    ("shan", "shn"),
    ("sinhala", "si"),
    ("slovak", "sk"),
    ("slovenian", "sl"),
    ("inari sami", "smn"),
    ("shona", "sn"),
    ("somali", "so"),
    ("albanian", "sq"),
    ("serbian", "sr"),
    ("serbian (cyrillic)", "sr-Cyrl"),
    ("serbian (latin)", "sr-Latn"),
    ("southern sotho", "st"),
    ("sundanese", "su"),
    ("sundanese (latin)", "su-Latn"),
    ("swedish", "sv"),
    ("swahili", "sw"),
    ("syriac", "syr"),
    ("silesian", "szl"),
    ("tamil", "ta"),
    ("telugu", "te"),
    ("teso", "teo"),
    ("tajik", "tg"),
    ("thai", "th"),
    ("tigrinya", "ti"),
    ("turkmen", "tk"),
    ("tswana", "tn"),
    ("tongan", "to"),
    ("toki pona", "tok"),
    ("turkish", "tr"),
    ("tatar", "tt"),
    ("tasawaq", "twq"),
    ("tuvinian", "tyv"),
    ("central atlas tamazight", "tzm"),
    ("uyghur", "ug"),
    ("ukrainian", "uk"),
    ("urdu", "ur"),
    ("uzbek", "uz"),
    ("uzbek (arabic)", "uz-Arab"),
    ("uzbek (cyrillic)", "uz-Cyrl"),
    ("uzbek (latin)", "uz-Latn"),
    ("vai", "vai"),
    ("vai (latin)", "vai-Latn"),
    ("vai (vai)", "vai-Vaii"),
    ("venetian", "vec"),
    ("vietnamese", "vi"),
    ("makhuwa", "vmw"),
    ("vunjo", "vun"),
    ("walser", "wae"),
    ("wolof", "wo"),
    ("xhosa", "xh"),
    ("kangri", "xnr"),
    ("soga", "xog"),
    ("yangben", "yav"),
    ("yiddish", "yi"),
    ("yoruba", "yo"),
    ("nheengatu", "yrl"),
    ("cantonese", "yue"),
    ("cantonese (simplified)", "yue-Hans"),
    ("cantonese (traditional)", "yue-Hant"),
    ("zhuang", "za"),
    ("standard moroccan tamazight", "zgh"),
    ("chinese", "zh"),
    ("chinese (simplified)", "zh-Hans"),
    ("chinese (traditional)", "zh-Hant"),
    ("zulu", "zu"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{PlaybackSource, SelectedTracks, SubtitleDecision};

    fn audio(
        language: Option<&str>,
        codec: Option<&str>,
        channels: Option<i64>,
        layout: Option<&str>,
        title: Option<&str>,
        embedded_title: Option<&str>,
    ) -> AudioTrack {
        AudioTrack {
            language: language.map(str::to_owned),
            codec: codec.map(str::to_owned),
            channels,
            layout: layout.map(str::to_owned),
            title: title.map(str::to_owned),
            embedded_title: embedded_title.map(str::to_owned),
            ..Default::default()
        }
    }

    fn sub(
        language: Option<&str>,
        codec: Option<&str>,
        title: Option<&str>,
        external: bool,
        forced: bool,
        hi: bool,
        index: Option<i64>,
    ) -> VersionSubtitleTrack {
        VersionSubtitleTrack {
            language: language.map(str::to_owned),
            codec: codec.map(str::to_owned),
            title: title.map(str::to_owned),
            external: Some(external),
            forced: Some(forced),
            hearing_impaired: Some(hi),
            index,
            ..Default::default()
        }
    }

    #[test]
    fn owner_id_detail_vs_player() {
        // Detail falls back to content_id even for episodes without a series_id.
        assert_eq!(detail_owner_id(Some("show"), "ep-1"), "show");
        assert_eq!(detail_owner_id(Some("  "), "ep-1"), "ep-1");
        assert_eq!(detail_owner_id(None, "movie-7"), "movie-7");

        // Player requires episode with non-blank series_id, or movie with non-blank owner.
        assert_eq!(
            player_owner_id(Some("episode"), Some("show"), "ep-1").as_deref(),
            Some("show")
        );
        assert_eq!(player_owner_id(Some("episode"), Some(" "), "ep-1"), None);
        assert_eq!(
            player_owner_id(Some("movie"), None, "movie-7").as_deref(),
            Some("movie-7")
        );
        assert_eq!(player_owner_id(Some("movie"), None, "  "), None);
        assert_eq!(player_owner_id(Some("video"), Some("show"), "v-1"), None);
    }

    #[test]
    fn server_language_tag_handles_tags_und_and_english_names() {
        assert_eq!(server_language_tag(Some("eng")).as_deref(), Some("eng"));
        assert_eq!(server_language_tag(Some("pt-BR")).as_deref(), Some("pt-BR"));
        assert_eq!(
            server_language_tag(Some("zh_Hans")).as_deref(),
            Some("zh_Hans")
        );
        assert_eq!(server_language_tag(Some("UND")), None);
        assert_eq!(server_language_tag(Some("  ")), None);
        assert_eq!(server_language_tag(Some("English")).as_deref(), Some("en"));
        assert_eq!(server_language_tag(Some("japanese")).as_deref(), Some("ja"));
        assert_eq!(server_language_tag(Some("Klingon")), None);
    }

    #[test]
    fn hearing_impaired_title_matches_tokens_and_phrases() {
        assert!(hearing_impaired_title("English SDH"));
        assert!(hearing_impaired_title("English [CC]"));
        assert!(hearing_impaired_title("Closed Caption"));
        assert!(hearing_impaired_title("Hearing-Impaired"));
        assert!(hearing_impaired_title("hearing impaired"));
        assert!(!hearing_impaired_title("Access"));
        assert!(!hearing_impaired_title("French"));
    }

    #[test]
    fn resolve_audio_ordinal_signature_position_and_language_rank() {
        let main = audio(
            Some("eng"),
            Some("truehd"),
            Some(8),
            Some("7.1"),
            Some("English Atmos"),
            None,
        );
        let commentary_en = audio(
            Some("en"),
            Some("ac3"),
            Some(2),
            Some("stereo"),
            Some("Commentary"),
            None,
        );
        let commentary_eng = audio(
            Some("eng"),
            Some("ac3"),
            Some(2),
            Some("stereo"),
            Some("Commentary"),
            None,
        );
        let jpn = audio(
            Some("jpn"),
            Some("aac"),
            Some(2),
            Some("stereo"),
            None,
            Some("Stereo"),
        );

        let version = FileVersion {
            audio_tracks: Some(vec![main.clone(), commentary_en]),
            ..Default::default()
        };
        let mut choice = audio_choice(&version, 1).expect("audio choice");
        assert_eq!(
            resolve_audio_ordinal(&choice, &[commentary_eng, main.clone(), jpn.clone()]),
            Some(0)
        );
        assert_eq!(
            resolve_audio_ordinal(&choice, &[jpn.clone(), main.clone()]),
            Some(1)
        );
        choice.audio_track_index = Some(0);
        assert_eq!(
            resolve_audio_ordinal(&choice, &[jpn.clone(), main]),
            Some(1)
        );
        assert_eq!(resolve_audio_ordinal(&choice, &[jpn]), None);
    }

    #[test]
    fn player_plays_and_write_for_embedded_and_external_subtitles() {
        let version = FileVersion {
            file_id: Some("42".to_owned()),
            subtitle_tracks: Some(vec![
                sub(
                    Some("eng"),
                    Some("subrip"),
                    Some("English SDH"),
                    false,
                    false,
                    false,
                    Some(2),
                ),
                sub(
                    Some("jpn"),
                    Some("ass"),
                    Some("Japanese"),
                    true,
                    false,
                    false,
                    None,
                ),
            ]),
            ..Default::default()
        };
        let title = PlayedTitle {
            owner_id: Some("show"),
            versions: &[version],
        };
        // Embedded subtitle: external count is 1, so embedded track 0 has combined index 1.
        let plan = PlaybackPlan {
            source: Some(PlaybackSource {
                media_file_id: Some("42".to_owned()),
                ..Default::default()
            }),
            selected_tracks: Some(SelectedTracks {
                audio: None,
                subtitle: Some(TrackIdentity {
                    id: Some("file:42:subtitle:1".to_owned()),
                    index: Some(1),
                }),
            }),
            subtitle: Some(SubtitleDecision {
                mode: None,
                embedded: None,
                inventory: Some(vec![Some(SubtitleInventoryItem {
                    source: Some("embedded".to_owned()),
                    stream_index: Some(2),
                    combined_index: Some(1),
                    track_id: Some("file:42:subtitle:1".to_owned()),
                    language: Some("eng".to_owned()),
                    codec: Some("subrip".to_owned()),
                    ..Default::default()
                })]),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pick = PlayerTrackPick {
            kind: PlayerTrackKind::Subtitle,
            index: 1,
            file_id: "42".to_owned(),
        };
        assert!(player_plays(&pick, &plan, Some("42")));
        let write = player_write_for(title, &plan, &pick, Some("42")).expect("write");
        assert_eq!(
            (write.owner_id.as_str(), write.kind),
            ("show", PlayerTrackKind::Subtitle)
        );
        let TrackChoice::Subtitle(subtitle) = write.body else {
            panic!("a subtitle pick wrote {:?}", write.body);
        };
        assert_eq!(subtitle.subtitle_track_index, Some(1));
        assert_eq!(subtitle.subtitle_language.as_deref(), Some("eng"));
        assert_eq!(subtitle.subtitle_mode.as_deref(), Some("always"));
        let sig = subtitle.track_signature.expect("sig");
        assert_eq!(sig.source.as_deref(), Some("embedded"));
        assert_eq!(sig.hearing_impaired, Some(true));
    }
}
