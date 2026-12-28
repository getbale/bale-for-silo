//! Play in a card's menu starts its title without the title's page (TvHomeScreen.kt's onPlayItem,
//! TvVideoPlaybackStarter.kt; tvOS SectionRow.playItem). The tracks are Auto, as the page would start them.

use std::sync::Arc;

use bale_core::api::{Api, ApiError};
use bale_core::catalog::title::Title;
use bale_core::formatting::DisplayMatch;
use bale_core::session_memory::Memory;
use bale_core::title_calls::TitleArguments;
use bale_core::title_choice::{AudioCapabilities, AutoSettings, Launch, Viewer};

use crate::page::Call;

/// The toast when the title can't be loaded or is none that plays.
pub const FAILED: &str = "Couldn't load playback details. Try again.";

/// Reads what the player needs of a card's title.
#[derive(Clone, Debug)]
pub struct CardPlay {
    /// The episode a series card resumes, else its own title.
    pub content_id: String,
    /// The library the card's row opens its titles in.
    pub library: Option<String>,
    /// What is known of the setting ([`AutoSettings::read`]).
    pub audio_language: Option<String>,
    pub display_match: Option<DisplayMatch>,
}

/// None: a series or season, which never plays itself.
pub type Playable = Option<(Arc<Title>, Launch)>;

impl Call for CardPlay {
    type Answer = Playable;

    fn name(&self) -> &'static str {
        "play"
    }

    fn make(&self, api: Api, memory: &Memory) -> Result<Playable, ApiError> {
        // A title is remembered for five minutes, and the player resumes from this one's saved position: read it fresh.
        memory.titles.forget(&self.content_id);
        let arguments = TitleArguments::for_page(self.content_id.clone(), self.library.clone());
        let title = memory.titles.title(api, &arguments)?;
        if title.plays_episodes() {
            return Ok(None);
        }
        let auto = AutoSettings::read(api, self.audio_language.as_deref())?;
        let viewer = Viewer {
            display_match: self.display_match.clone(),
            auto: Some(auto.on(AudioCapabilities::of_bale())),
        };
        let launch = title.launch(viewer, None);
        Ok(Some((title, launch)))
    }
}

#[cfg(test)]
mod tests;
