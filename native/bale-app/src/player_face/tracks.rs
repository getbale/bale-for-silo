//! The audio and subtitle tracks of the file that plays, as the controls name them and the shelf lists them: a title's page
//! has the same rows, without Auto's, since here a pick names a track or Off.

use bale_core::formatting::options::{SelectorKind, SelectorOption};
use bale_core::models::{AudioTrack, FileVersion};
use bale_core::playback_closed_captions::{
    CHANNELS, ClosedCaptionsState, seen_bit, track_index_of,
};

use super::{Cx, PlayerFace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Subtitles,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackRow {
    name: String,
    /// What tells tracks of one language apart; Off has none.
    attributes: Option<String>,
    pub is_selected: bool,
    pub index: i32,
    /// False: a subtitle that no route can show. It is listed, but takes neither focus nor Select.
    pub is_enabled: bool,
}

impl TrackRow {
    fn of(option: SelectorOption) -> Option<Self> {
        let index = option.track_index?;
        let detail = Some(option.detail);
        Some(Self {
            name: option.title,
            attributes: detail.filter(|text| index >= 0 && !text.trim().is_empty()),
            is_selected: option.is_selected,
            index,
            is_enabled: option.is_enabled,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn label(&self) -> String {
        match &self.attributes {
            Some(attributes) => format!("{} · {attributes}", self.name),
            None => self.name.clone(),
        }
    }

    pub fn spoken_name(&self) -> String {
        let selected = self.is_selected.then_some("Selected");
        let parts = [
            Some(self.name.as_str()),
            self.attributes.as_deref(),
            selected,
        ];
        let said = |part: &&str| !part.trim().is_empty();
        let parts: Vec<&str> = parts.into_iter().flatten().filter(said).collect();
        parts.join(", ")
    }

    /// Off is no track, but a channel of closed captions is one.
    pub fn is_track(&self) -> bool {
        self.index != -1
    }
}

/// What the controls say of the tracks.
#[derive(Debug)]
pub struct Tracks {
    pub audio: String,
    pub subtitles: String,
    pub has_audio_choice: bool,
    /// The closed captions that were found in the video.
    captions: ClosedCaptionsState,
}

impl Default for Tracks {
    fn default() -> Self {
        Self {
            audio: String::new(),
            subtitles: "Off".to_owned(),
            has_audio_choice: false,
            captions: ClosedCaptionsState::new(),
        }
    }
}

/// After the server's tracks a row for each channel. While captions are on, theirs is the only one that is checked.
fn add_captions(rows: &mut Vec<TrackRow>, captions: &ClosedCaptionsState) {
    let listed = captions.listed();
    let are_on = captions.selected != 0;
    if are_on {
        rows.iter_mut().for_each(|row| row.is_selected = false);
    }
    let channels = (1..=CHANNELS).filter(|channel| listed & seen_bit(*channel) != 0);
    rows.extend(channels.filter_map(|channel| {
        Some(TrackRow {
            name: if captions.uses_short_title(channel) {
                "CC".to_owned()
            } else {
                format!("CC{channel}")
            },
            attributes: None,
            is_selected: are_on && channel == captions.channel,
            index: track_index_of(channel)?,
            is_enabled: true,
        })
    }));
}

impl PlayerFace {
    /// What the title says of the file that plays; None when it doesn't list it.
    pub(super) fn playing_file(&self) -> Option<&FileVersion> {
        let file = self.attempt.as_ref()?.playing_file();
        self.opened.title.version(file)
    }

    /// The tracks of the plan: an ordinal of the audio, and the subtitle's index, -1 for none.
    fn playing_tracks(&self) -> Option<(Option<i32>, i32)> {
        let playing = self.attempt.as_ref()?.playing.as_ref()?;
        let selected = playing.plan.selected_tracks.as_ref();
        let index = |index: Option<i64>| index.and_then(|index| i32::try_from(index).ok());
        let audio = index(selected.and_then(|tracks| tracks.audio.as_ref()?.index));
        let subtitle = index(selected.and_then(|tracks| tracks.subtitle.as_ref()?.index));
        Some((
            audio.or(playing.audio_index),
            subtitle.or(playing.subtitle_index).unwrap_or(-1),
        ))
    }

    pub(super) fn playing_audio(&self) -> Option<&AudioTrack> {
        let index = usize::try_from(self.playing_tracks()?.0?).ok()?;
        self.playing_file()?.audio_tracks.as_ref()?.get(index)
    }

    pub(super) fn track_rows(&self, kind: Kind) -> Vec<TrackRow> {
        let Some((audio, subtitle)) = self.playing_tracks() else {
            return Vec::new();
        };
        let selector = match kind {
            Kind::Audio => SelectorKind::Audio,
            Kind::Subtitles => SelectorKind::Subtitles,
        };
        let file = self
            .attempt
            .as_ref()
            .and_then(|attempt| attempt.playing_file());
        // The host names the file, so the display that Auto goes by doesn't matter here.
        let options = (self.opened.title).track_rows(selector, file, (audio, Some(subtitle)), None);
        let mut rows: Vec<TrackRow> = options.into_iter().filter_map(TrackRow::of).collect();
        if kind == Kind::Subtitles {
            add_captions(&mut rows, &self.tracks.captions);
        }
        rows
    }

    /// What the playback's figures say of the subtitles. None: nothing plays yet.
    pub fn subtitles_in_figures(&self) -> Option<String> {
        let rows = self.track_rows(Kind::Subtitles);
        let selected = rows.iter().find(|row| row.is_selected);
        let name = selected.map_or("Off", TrackRow::name);
        (!rows.is_empty()).then(|| name.to_owned())
    }

    /// Another track plays, or closed captions were found or switched.
    pub(super) fn take_tracks(&mut self, captions: ClosedCaptionsState, cx: &mut Cx) {
        self.note_captions(captions);
        self.send_controls(cx);
    }

    pub(super) fn note_captions(&mut self, captions: ClosedCaptionsState) {
        self.tracks.captions = captions;
        self.update_track_values();
    }

    pub(super) fn update_track_values(&mut self) {
        let audio = self.track_rows(Kind::Audio);
        let subtitles = self.track_rows(Kind::Subtitles);
        let selected = |rows: &[TrackRow]| {
            let row = rows.iter().find(|row| row.is_selected);
            row.map(|row| row.name.clone())
        };
        let tracks = &mut self.tracks;
        tracks.audio = selected(&audio).unwrap_or_default();
        tracks.subtitles = selected(&subtitles).unwrap_or_else(|| "Off".to_owned());
        tracks.has_audio_choice = audio.len() > 1;
    }
}
