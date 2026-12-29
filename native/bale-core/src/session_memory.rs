//! What the calls to one server remember for each other, whoever makes them: a page of native/bale-app, the player, or a
//! caller of abi_api.rs.

use std::sync::Arc;

use crate::artwork_settings::KnownContract;
use crate::calendar_calls::ArtMemory;
use crate::early_answer::Early;
use crate::home_layout::HomePreviews;
use crate::household::Household;
use crate::known_artwork::KnownArtwork;
use crate::landing_calls::{HomeRead, KnownItemLimit};
use crate::look::LookMemory;
use crate::request_calls::RequestsMemory;
use crate::title_calls::TitleMemory;
use crate::viewer_settings::ViewerSettings;

#[derive(Default)]
pub struct Memory {
    pub settings_contract: KnownContract,
    pub artwork: KnownArtwork,
    pub item_limit: KnownItemLimit,
    pub calendar_art: ArtMemory,
    pub requests: RequestsMemory,
    pub titles: TitleMemory,
    /// Shared with the pages, which read it without a call.
    pub household: Arc<Household>,
    pub settings: ViewerSettings,
    pub home_previews: HomePreviews,
    /// Home's rows, asked for before Home is there (landing_calls/early.rs).
    pub early_home: Early<HomeRead>,
    pub look: LookMemory,
}

impl Memory {
    /// Another profile acts, or nobody: what was known of the one before is not the next one's.
    pub fn forget_viewer(&self) {
        self.settings.forget();
        self.look.forget();
        self.early_home.forget();
    }
}
