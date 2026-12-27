//! A title with its picks and what Auto goes by: the file and the tracks that Play starts, and what the page says of them.

use serde::Serialize;

use super::auto_audio::best_ordinal;
use super::{PickedAudio, Picks, Viewer};
use crate::catalog::title::Title;
use crate::formatting::options::{
    MenuChoice, SelectorKind, SelectorOption, SelectorStates, selector_menu, selector_states,
};
use crate::formatting::summary::{Summary, SummaryChoice, subtitle_launch_index, summary};
use crate::formatting::{VersionChoice, edition_key};
use crate::models::FileVersion;
use crate::track_preferences::resolve_audio_ordinal;

pub struct Chosen<'a> {
    pub(super) title: &'a Title,
    pub(super) viewer: &'a Viewer,
    /// They hold for the title.
    pub(super) picks: Picks,
    pub(super) picked_audio: Option<&'a PickedAudio>,
}

/// What a start is given; `None` leaves it to the start.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Launch {
    pub file_id: Option<String>,
    pub edition_id: Option<String>,
    /// Only a picked one: the server resolves the others from the choice it keeps.
    pub audio_index: Option<i32>,
    /// Off is -1, and so is an Auto that shows none.
    pub subtitle_index: Option<i32>,
    /// It starts at the beginning, whatever position is saved.
    pub starts_over: bool,
}

impl<'a> Chosen<'a> {
    pub fn version(&self) -> Option<&'a FileVersion> {
        self.picks.file(self.title, self.viewer)
    }

    /// The three values of "…" and the parts of the details line; `None` without a file.
    pub fn summary(&self) -> Option<Summary> {
        summary(&self.summary_choice())
    }

    /// Which selectors can open.
    pub fn selectors(&self) -> SelectorStates {
        selector_states(&self.version_choice())
    }

    /// The rows of a selector; `None` when it can't open.
    pub fn menu(&self, kind: SelectorKind) -> Option<Vec<SelectorOption>> {
        let menu = selector_menu(
            kind,
            &MenuChoice {
                version: self.version_choice(),
                audio_index: self.picks.audio_index,
                subtitle_index: self.picks.subtitle_index,
                preferred_subtitle_language: self.title.effective_subtitle_language.as_deref(),
            },
        );
        menu.interactive.then_some(menu.options)
    }

    /// The picks, and for subtitles on Auto the track their value shows (TvItemDetailScreen.kt subtitleLaunchSelection): a
    /// start without a subtitle means Off, so leaving it out would drop a saved choice.
    pub fn launch(self) -> Launch {
        let subtitle_index =
            (self.picks.subtitle_index).or_else(|| subtitle_launch_index(&self.summary_choice()));
        let starts_over = self.starts_over();
        Launch {
            file_id: self.picks.file_id,
            edition_id: self.picks.edition_id,
            audio_index: self.picks.audio_index,
            subtitle_index,
            starts_over,
        }
    }

    /// The saved position is another edition's or part's (DetailResume.kt), which has a clock of its own.
    pub fn starts_over(&self) -> bool {
        let title = self.title;
        if title.last_file_id.is_none() && title.last_edition_key.is_none() {
            return false;
        }
        let Some(shown) = self.version() else {
            return false;
        };
        let last = title.last_file_id.as_deref();
        let Some(last) = last.and_then(|id| title.version(Some(id))) else {
            let saved = title.last_edition_key.as_deref();
            return saved.is_some()
                && edition_key(saved) != edition_key(shown.edition_key.as_deref());
        };
        if last.file_id != shown.file_id {
            let part = |file: &FileVersion| file.presentation_part_index.unwrap_or(1);
            let is_other_group = last.presentation_group_key != shown.presentation_group_key;
            if part(last) != part(shown)
                || (is_multipart(last) || is_multipart(shown)) && is_other_group
            {
                return true;
            }
        }
        edition_key(last.edition_key.as_deref()) != edition_key(shown.edition_key.as_deref())
    }

    /// The audio track that Auto plays: the one of the viewer's own choice for the series, even before the server knows it
    /// (TvItemDetailViewModel.kt), else the one the console's policy takes.
    pub(super) fn automatic_audio(&self) -> Option<i32> {
        let file = self.version()?;
        let tracks = file.audio_tracks.as_deref().unwrap_or_default();
        let chosen = match self.picked_audio {
            Some(PickedAudio { choice, .. }) => {
                let choice = choice.as_ref();
                let ordinal = choice.and_then(|choice| resolve_audio_ordinal(choice, tracks));
                ordinal.map(i64::from)
            }
            None => file.effective_audio_track_index,
        };
        let chosen = chosen.and_then(|ordinal| usize::try_from(ordinal).ok());
        let ordinal = chosen.filter(|&ordinal| ordinal < tracks.len());
        let ordinal = ordinal.or_else(|| {
            let auto = self.viewer.auto.as_ref()?;
            best_ordinal(tracks, auto.audio_language.as_deref(), &auto.audio)
        })?;
        i32::try_from(ordinal).ok()
    }

    fn version_choice(&self) -> VersionChoice<'_> {
        self.title.version_choice(
            self.picks.file_id.as_deref(),
            self.picks.edition_id.as_deref(),
            self.viewer.display_match.as_ref(),
        )
    }

    fn summary_choice(&self) -> SummaryChoice<'_> {
        let title = self.title;
        let auto = self.viewer.auto.as_ref();
        SummaryChoice {
            version: self.version_choice(),
            audio_index: self.picks.audio_index,
            subtitle_index: self.picks.subtitle_index,
            automatic_audio_known: auto.is_some(),
            automatic_audio_ordinal: self.automatic_audio(),
            effective_subtitle_language: title.effective_subtitle_language.as_deref(),
            effective_subtitle_mode: title.effective_subtitle_mode.as_deref(),
            effective_show_forced: title.effective_show_forced_subtitles,
            effective_track_signature: title.effective_subtitle_track_signature.as_ref(),
            auto_context: auto.and_then(|auto| auto.subtitles.as_ref()),
        }
    }
}

fn is_multipart(file: &FileVersion) -> bool {
    let is_several = |count: Option<i64>| count.is_some_and(|count| count > 1);
    is_several(file.presentation_part_total) || is_several(file.presentation_part_index)
}
