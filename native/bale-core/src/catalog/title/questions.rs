//! What the player and its start ask a title: the file they play, and the rules that need the title's files. The rules
//! are their own modules'; only the files come from here.

use super::Title;
use crate::formatting::options::{MenuChoice, SelectorKind, SelectorOption, track_options};
use crate::formatting::{DisplayMatch, VersionChoice};
use crate::models::{DeviceCapabilities, Marker};
use crate::skip_markers::{MarkerRange, MarkerTimeline};
use crate::title_choice::{Launch, Pick, TitleChoice, Viewer};
use crate::tone_map;
use crate::track_preferences::{PlayedTitle, player_owner_id};

impl Title {
    /// Where the skippable parts of one of its files run: the catalog names one of each kind at most.
    pub fn markers(&self, file_id: Option<&str>) -> MarkerTimeline {
        let Some(file) = self.version(file_id) else {
            return MarkerTimeline::empty();
        };
        let range = |marker: &Option<Marker>| {
            let marker = marker.as_ref()?;
            Some(MarkerRange::new(marker.start?, marker.end?))
        };
        MarkerTimeline::resolve(
            None,
            range(&file.intro),
            range(&file.credits),
            range(&file.recap),
            range(&file.preview),
        )
    }

    /// The file its page shows and Play starts, with these picks.
    pub fn version_choice<'a>(
        &'a self,
        file_id: Option<&'a str>,
        edition_id: Option<&'a str>,
        display_match: Option<&'a DisplayMatch>,
    ) -> VersionChoice<'a> {
        VersionChoice {
            versions: self.versions(),
            variants: self.variants(),
            display_match,
            file_id,
            edition_id,
            last_file_id: self.last_file_id.as_deref(),
            last_edition_key: self.last_edition_key.as_deref(),
            in_progress: self
                .playback_position_seconds
                .is_some_and(|position| position > 0.0),
            preferred_quality: None,
        }
    }

    /// The running player's menus: the rows of the file it plays, with these tracks selected. A file the title lacks shows
    /// the rows of the one Auto takes.
    pub fn track_rows(
        &self,
        kind: SelectorKind,
        file: Option<&str>,
        (audio_index, subtitle_index): (Option<i32>, Option<i32>),
        display_match: Option<&DisplayMatch>,
    ) -> Vec<SelectorOption> {
        let choice = MenuChoice {
            version: self.version_choice(file, None, display_match),
            audio_index,
            subtitle_index,
            preferred_subtitle_language: self.effective_subtitle_language.as_deref(),
        };
        track_options(kind, &choice)
    }

    /// How a start goes that no title page chose: a card's, the next episode's, or that of an extra, which names its file.
    pub fn launch(&self, viewer: Viewer, file: Option<String>) -> Launch {
        let mut choice = TitleChoice::default();
        choice.set_viewer(viewer);
        // One that isn't there leaves it to Auto.
        choice.pick(self, &Pick::Version { file });
        choice.of(self).launch()
    }

    /// The file that these picks of a file and an edition start on a console with these claims.
    pub fn start_file(
        &self,
        (file, edition): (Option<&str>, Option<&str>),
        display_match: Option<&DisplayMatch>,
        device: &DeviceCapabilities,
    ) -> Result<StartFile<'_>, StartRefusal> {
        if file.is_some() && self.version(file).is_none() {
            return Err(StartRefusal::PickedFileGone);
        }
        let choice = self.version_choice(file, edition, display_match);
        let index = crate::formatting::select_version(&choice);
        let file = &self.versions()[index.ok_or(StartRefusal::NothingPlayable)?];
        Ok(StartFile {
            file_id: file.file_id.as_deref(),
            manages_dynamic_range: tone_map::can_manage(file, device),
        })
    }

    /// Whose choices of tracks its player remembers, and for which files.
    pub fn played(&self) -> PlayedTitle<'_> {
        let kind = Some(self.kind.as_str());
        PlayedTitle {
            owner_id: player_owner_id(kind, self.series_id.as_deref(), &self.content_id),
            versions: self.versions(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartFile<'a> {
    pub file_id: Option<&'a str>,
    /// The client tone-maps this file for the display (`tone_map::can_manage`).
    pub manages_dynamic_range: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize), serde(rename_all = "snake_case"))]
pub enum StartRefusal {
    PickedFileGone,
    NothingPlayable,
}

#[cfg(test)]
mod by_name;
#[cfg(test)]
mod tests;
