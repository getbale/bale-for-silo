//! What the calls to one server remember for each other, whoever makes them: C# (abi_api.rs) or a page of native/bale-app.

use crate::artwork_settings::KnownContract;
use crate::calendar_calls::ArtMemory;
use crate::home_layout::HomePreviews;
use crate::landing_calls::KnownItemLimit;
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
    pub settings: ViewerSettings,
    pub home_previews: HomePreviews,
}
