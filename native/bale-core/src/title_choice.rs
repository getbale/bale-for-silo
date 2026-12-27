//! Which file, audio and subtitles Play starts, and what the title page says about them: the viewer's picks, and what
//! Auto goes by. Picks belong to the title that plays, never to its series or season.
//!
//! A Version or Edition pick carries the tracks as Apple TV does (TVItemDetailView.swift selectVersion / selectEdition,
//! Apple 417508d9; owner, 2026-11-18), not as Android's onVersionSelected, which clears both.

mod auto_audio;
mod auto_settings;
mod chosen;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::catalog::title::Title;
use crate::formatting::auto_subtitle::{AutoContext, subtitle_index_after_version_pick};
use crate::formatting::options::SelectorKind;
use crate::formatting::summary::Summary;
use crate::formatting::{DisplayMatch, playback_editions};
use crate::models::{AudioPreferenceUpdate, FileVersion};
use crate::track_preferences::{
    PlayerTrackChoiceReturn, TrackChoice, audio_choice, combined_subtitle_selection_indexes,
    detail_owner_id, subtitle_choice,
};

pub use auto_audio::AudioCapabilities;
pub use auto_settings::AutoSettings;
pub use chosen::{Chosen, Launch};

/// What a page holds of the choice. A series' page plays one episode after the other, each with its own picks.
#[derive(Clone, Debug, Default)]
pub struct TitleChoice {
    viewer: Viewer,
    /// By the title that plays.
    picks: HashMap<String, Picks>,
    /// By the movie or series that the server keeps an audio choice for.
    audio: HashMap<String, PickedAudio>,
    settled: Option<Settled>,
}

/// What Auto goes by.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Viewer {
    /// Bale's display resolution matching; without it Auto takes the server's order.
    #[serde(rename = "match")]
    pub display_match: Option<DisplayMatch>,
    /// `None` until the viewer's settings are read: the page names no automatic track before that.
    pub auto: Option<AutoTracks>,
}

/// What decides the tracks nobody picked: the viewer's settings, and what the console can play.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AutoTracks {
    pub audio_language: Option<String>,
    pub subtitles: Option<AutoContext>,
    pub audio: AudioCapabilities,
}

/// The viewer's picks for one title; `None` is Auto.
#[derive(Clone, Debug, Default, PartialEq)]
struct Picks {
    file_id: Option<String>,
    /// Version Auto picks inside it.
    edition_id: Option<String>,
    /// An ordinal into the file's audio tracks.
    audio_index: Option<i32>,
    /// A combined external-first index; -1 is Off.
    subtitle_index: Option<i32>,
    /// The file that the tracks were picked on.
    track_file_id: Option<String>,
}

/// An audio pick stays over the server's older answers until the same title answers with other effective tracks
/// (TvItemDetailViewModel.kt, PickedSeriesChoiceBaseline.kt). Another episode's different ordinals don't end it.
#[derive(Clone, Debug)]
struct PickedAudio {
    content_id: String,
    effective: Vec<Option<i64>>,
    /// `None` is Auto again.
    choice: Option<AudioPreferenceUpdate>,
}

/// The values of the page's title when nothing was still to come; `None` where it had no file.
#[derive(Clone, Debug)]
struct Settled {
    content_id: String,
    values: Option<Summary>,
}

/// A row of a selector's menu, named by what it stands for; `None` is Auto.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pick {
    Edition { edition: Option<String> },
    Version { file: Option<String> },
    Audio { track: Option<i32> },
    Subtitles { track: Option<i32> },
}

/// What a pick leaves to do.
#[derive(Debug, PartialEq)]
pub enum Picked {
    /// Nothing: a file and an edition are this page's own, and without a file there is no track.
    Kept,
    /// A track: the server keeps it for the movie or the series (no other title's), and the title is read again after
    /// that, since its effective tracks are others then.
    Track(Option<Box<TrackWrite>>),
    /// The file has no such track.
    Refused,
}

/// PUT /api/v2/audio-prefs/{owner_id} or subtitle-prefs; without a body the choice is taken back.
#[derive(Debug, PartialEq, Serialize)]
pub struct TrackWrite {
    pub owner_id: String,
    pub kind: SelectorKind,
    pub body: Option<TrackChoice>,
}

impl TitleChoice {
    /// False when Auto goes by the same as before.
    pub fn set_viewer(&mut self, viewer: Viewer) -> bool {
        let is_new = self.viewer != viewer;
        self.viewer = viewer;
        is_new
    }

    /// The title with the picks that hold for it. What its files no longer have falls away for good.
    pub fn of<'a>(&'a mut self, title: &'a Title) -> Chosen<'a> {
        let picks = self.held(title);
        Chosen {
            title,
            viewer: &self.viewer,
            picks,
            picked_audio: self.picked_audio(title),
        }
    }

    pub fn pick(&mut self, title: &Title, pick: &Pick) -> Picked {
        let current = self.held(title);
        let picks = match pick {
            // TvItemDetailViewModel.onEditionSelected: picking an edition puts Version back on Auto inside it.
            Pick::Edition { edition } => {
                let picks = Picks::of_file(None, edition.clone());
                current.carried_to(picks, false, title, &self.viewer)
            }
            Pick::Version { file } => {
                let picks = Picks::of_file(file.clone(), current.edition_id.clone());
                current.carried_to(picks, true, title, &self.viewer)
            }
            Pick::Audio { track } => Picks {
                audio_index: *track,
                ..current
            },
            Pick::Subtitles { track } => Picks {
                subtitle_index: *track,
                ..current
            },
        };
        if let Pick::Audio { track } = *pick {
            self.keep_audio(title, picks.file(title, &self.viewer), track);
        }
        self.picks.insert(title.content_id.clone(), picks);
        let held = self.held(title);
        match held.file(title, &self.viewer) {
            Some(file) => written(title, file, pick),
            None => Picked::Kept,
        }
    }

    /// A player saved a track picked in it as this page's movie or series choice (silo-roku 3ae62aa reseedTracks;
    /// TvItemDetailViewModel.kt refreshOnReturn): the server has the page's picks of that kind now, or something newer, so
    /// they go back to Auto. Version and Edition picks, and those of the other kind, stay. A page holds only its movie's or
    /// its series' episodes' picks, so all share the one owner.
    pub fn forget_tracks(&mut self, saved: &PlayerTrackChoiceReturn) {
        for picks in self.picks.values_mut() {
            if saved.audio {
                picks.audio_index = None;
            }
            if saved.subtitle {
                picks.subtitle_index = None;
            }
        }
        if saved.audio {
            self.audio.remove(&saved.owner_id);
        }
    }

    /// The values of what Play plays. On a page whose Play is an episode the last settled ones stay while the next
    /// episode's are still to come (TvItemDetailScreen.kt).
    ///
    /// `playable` is `None` while the title that plays isn't here.
    pub fn values(
        &mut self,
        page: &Title,
        playable: Option<&Title>,
        transitioning: bool,
    ) -> Option<Summary> {
        if (self.settled.as_ref()).is_some_and(|settled| settled.content_id != page.content_id) {
            self.settled = None;
        }
        let values = playable.and_then(|title| self.of(title).summary());
        if page.plays_episodes() && transitioning {
            return match &self.settled {
                Some(settled) => settled.values.clone(),
                None => values,
            };
        }
        self.settled = Some(Settled {
            content_id: page.content_id.clone(),
            values: values.clone(),
        });
        values
    }

    fn held(&mut self, title: &Title) -> Picks {
        let picks = self.picks.entry(title.content_id.clone()).or_default();
        *picks = std::mem::take(picks).held_by(title, &self.viewer);
        picks.clone()
    }

    fn keep_audio(&mut self, title: &Title, file: Option<&FileVersion>, track: Option<i32>) {
        let Some(file) = file.filter(|_| saves_tracks(title)) else {
            return;
        };
        let choice = match track.map(|ordinal| audio_choice(file, ordinal)) {
            // The file has no such track.
            Some(None) => return,
            Some(choice) => choice,
            None => None,
        };
        let picked = PickedAudio {
            content_id: title.content_id.clone(),
            effective: effective_audio(title),
            choice,
        };
        self.audio.insert(owner_id(title), picked);
    }

    fn picked_audio(&self, title: &Title) -> Option<&PickedAudio> {
        let picked = self.audio.get(&owner_id(title))?;
        let is_answered =
            picked.content_id == title.content_id && picked.effective != effective_audio(title);
        (!is_answered).then_some(picked)
    }
}

impl Picks {
    fn of_file(file_id: Option<String>, edition_id: Option<String>) -> Self {
        Self {
            file_id,
            edition_id,
            ..Self::default()
        }
    }

    /// The file that the page shows and Play starts with them.
    fn file<'t>(&self, title: &'t Title, viewer: &Viewer) -> Option<&'t FileVersion> {
        let choice = title.version_choice(
            self.file_id.as_deref(),
            self.edition_id.as_deref(),
            viewer.display_match.as_ref(),
        );
        let index = crate::formatting::select_version(&choice)?;
        title.versions().get(index)
    }

    /// These without what the title's files no longer have. A track belongs to the file it was picked on.
    fn held_by(mut self, title: &Title, viewer: &Viewer) -> Self {
        if self.file_id.is_some() && title.version(self.file_id.as_deref()).is_none() {
            self = Self::of_file(None, self.edition_id);
        }
        if let Some(picked) = &self.edition_id {
            let editions = playback_editions(title.versions(), title.variants());
            if !editions.iter().any(|edition| edition.id == *picked) {
                self.edition_id = None;
            }
        }
        let file = self.file(title, viewer);
        let file_id = file.and_then(|file| file.file_id.clone());
        if self.track_file_id != file_id {
            (self.audio_index, self.subtitle_index) = (None, None);
        }
        let audio = file.and_then(|file| file.audio_tracks.as_ref());
        let subtitles = file.and_then(|file| file.subtitle_tracks.as_deref());
        let subtitles = combined_subtitle_selection_indexes(subtitles.unwrap_or_default());
        let has_audio = |ordinal: usize| ordinal < audio.map_or(0, Vec::len);
        Self {
            audio_index: (self.audio_index)
                .filter(|&ordinal| usize::try_from(ordinal).is_ok_and(has_audio)),
            subtitle_index: (self.subtitle_index)
                .filter(|index| *index < 0 || subtitles.contains(index)),
            track_file_id: file_id,
            ..self
        }
    }

    /// `picks` of a file or an edition with the tracks of these ones (TVItemDetailView.swift): a pick that shows the same
    /// file keeps both. On another file the audio ordinal stays while that has as many tracks, though not for an edition,
    /// and the subtitle moves to the matching track.
    fn carried_to(self, picks: Self, keeps_audio: bool, title: &Title, viewer: &Viewer) -> Self {
        let (shown, next) = (self.file(title, viewer), picks.file(title, viewer));
        let file_id = next.and_then(|file| file.file_id.clone());
        let is_same = shown.and_then(|file| file.file_id.as_ref()) == file_id.as_ref();
        Self {
            audio_index: self.audio_index.filter(|_| is_same || keeps_audio),
            subtitle_index: (self.subtitle_index)
                .and_then(|index| subtitle_index_after_version_pick(index, shown, next)),
            track_file_id: file_id,
            ..picks
        }
    }
}

/// What the server is told of a pick on the `file` that is shown.
fn written(title: &Title, file: &FileVersion, pick: &Pick) -> Picked {
    let (kind, track) = match *pick {
        Pick::Edition { .. } | Pick::Version { .. } => return Picked::Kept,
        Pick::Audio { track } => (SelectorKind::Audio, track),
        Pick::Subtitles { track } => (SelectorKind::Subtitles, track),
    };
    if !saves_tracks(title) {
        return Picked::Track(None);
    }
    let body = match (track, kind) {
        (None, _) => None,
        (Some(ordinal), SelectorKind::Audio) => audio_choice(file, ordinal).map(TrackChoice::Audio),
        (Some(index), _) => subtitle_choice(file, index).map(TrackChoice::Subtitle),
    };
    if body.is_none() && track.is_some() {
        return Picked::Refused;
    }
    Picked::Track(Some(Box::new(TrackWrite {
        owner_id: owner_id(title),
        kind,
        body,
    })))
}

/// The movie or the series that the server keeps a track choice for.
pub fn owner_id(title: &Title) -> String {
    detail_owner_id(title.series_id.as_deref(), &title.content_id)
}

fn saves_tracks(title: &Title) -> bool {
    matches!(title.kind.as_str(), "movie" | "episode")
}

fn effective_audio(title: &Title) -> Vec<Option<i64>> {
    let files = title.versions().iter();
    files.map(|file| file.effective_audio_track_index).collect()
}

#[cfg(test)]
mod tests;
