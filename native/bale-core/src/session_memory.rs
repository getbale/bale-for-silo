//! What the calls to one server remember for each other, whoever makes them: C# (abi_api.rs) or a page of native/bale-app.

use std::sync::Arc;

use crate::artwork_settings::KnownContract;
use crate::calendar_calls::ArtMemory;
use crate::home_layout::HomePreviews;
use crate::household::Household;
use crate::landing_calls::KnownItemLimit;
use crate::look::LookMemory;
use crate::request_calls::RequestsMemory;
use crate::title_calls::TitleMemory;
use crate::viewer_settings::ViewerSettings;

#[derive(Default)]
pub struct Memory {
    pub settings_contract: KnownContract,
    pub item_limit: KnownItemLimit,
    pub calendar_art: ArtMemory,
    pub requests: RequestsMemory,
    pub titles: TitleMemory,
    /// Shared with the pages, which read it without a call.
    pub household: Arc<Household>,
    pub settings: ViewerSettings,
    pub home_previews: HomePreviews,
    pub look: LookMemory,
}

impl Memory {
    /// Another profile acts, or nobody: what was known of the one before is not the next one's.
    pub fn forget_viewer(&self) {
        self.settings.forget();
        self.look.forget();
    }
}
