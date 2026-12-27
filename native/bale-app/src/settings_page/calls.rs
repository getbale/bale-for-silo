//! What the page asks the server. What it answers is in the session's settings, which the page draws from.

use bale_core::api::{Api, ApiError};
use bale_core::session_memory::Memory;
use bale_core::viewer_settings::Change;

use crate::page;

/// The numbers of the two reads ([`page::Call::group`]).
pub const PLAYBACK_READ: u8 = 0;
pub const SUBTITLES_READ: u8 = 1;

/// Changes of one kind go one at a time. The number is their place among [`super::SettingsPage`]'s changes on their way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Episodes,
    BufferingQuality,
    Audio,
    Subtitles,
}

impl ChangeKind {
    pub fn of(change: &Change) -> Self {
        match change {
            Change::NextEpisode(_)
            | Change::NextUpPromptSeconds(_)
            | Change::IntroSkipMode(_)
            | Change::AutoSkipCredits(_) => Self::Episodes,
            Change::BufferingQualityMode(_) => Self::BufferingQuality,
            Change::AudioLanguage(_) => Self::Audio,
            Change::SubtitleLanguage(_)
            | Change::SubtitleMode(_)
            | Change::ShowForcedSubtitles(_)
            | Change::SubtitleAppearance(_)
            | Change::AppearanceOfThisDevice(_) => Self::Subtitles,
        }
    }

    /// The server's choice of a title's tracks follows these settings.
    fn chooses_tracks(self) -> bool {
        matches!(self, Self::Audio | Self::Subtitles)
    }
}

/// `viewer`: whose settings they are.
#[derive(Debug, PartialEq)]
pub enum Call {
    Playback { viewer: u64 },
    Subtitles { viewer: u64 },
    Change { viewer: u64, change: Change },
}

impl page::Call for Call {
    type Answer = ();

    fn name(&self) -> &'static str {
        match self {
            Self::Playback { .. } => "the playback settings",
            Self::Subtitles { .. } => "the subtitle settings",
            Self::Change { change, .. } => match change {
                Change::NextEpisode(_) => "Next episode's change",
                Change::NextUpPromptSeconds(_) => "Next up prompt's change",
                Change::IntroSkipMode(_) => "Skip intros' change",
                Change::AutoSkipCredits(_) => "Skip credits' change",
                Change::AudioLanguage(_) => "the audio language's change",
                Change::BufferingQualityMode(_) => "the buffering quality's change",
                Change::SubtitleLanguage(_) => "the subtitle language's change",
                Change::SubtitleMode(_) => "the subtitle mode's change",
                Change::ShowForcedSubtitles(_) => "forced subtitles' change",
                Change::SubtitleAppearance(_) => "the subtitle look's change",
                Change::AppearanceOfThisDevice(_) => "the change of whose subtitle look counts",
            },
        }
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<(), ApiError> {
        let settings = &memory.settings;
        match self {
            Self::Playback { viewer } => settings.read_playback(api, *viewer),
            Self::Subtitles { viewer } => settings.read_subtitles(api, *viewer),
            Self::Change { viewer, change } => {
                let changed = settings.change(api, *viewer, change);
                // A failure doesn't say that the server has kept nothing.
                if ChangeKind::of(change).chooses_tracks() {
                    memory.titles.forget_all();
                }
                changed
            }
        }
    }

    fn outlives_the_visit(&self) -> bool {
        matches!(self, Self::Change { .. })
    }

    fn group(&self) -> Option<u8> {
        match self {
            Self::Playback { .. } => Some(PLAYBACK_READ),
            Self::Subtitles { .. } => Some(SUBTITLES_READ),
            Self::Change { .. } => None,
        }
    }

    #[cfg(any(test, feature = "debug-probes"))]
    fn empty_answer(&self) -> Option<()> {
        (!self.outlives_the_visit()).then_some(())
    }
}
