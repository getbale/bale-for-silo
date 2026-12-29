//! The settings that the player goes by, with what this Xbox has of them: how far the quality may be lowered, until the server
//! says it, and whether subtitles look as the console's captions, which the server doesn't know.

use std::sync::Arc;

use bale_core::api::{ApiError, Stop};
use bale_core::api_session::ApiSession;
use bale_core::app_storage::profile::Remembered;
use bale_core::app_storage::{StoreError, Stores};
use bale_core::viewer_settings::{AskMode, PlaybackSettings};

use super::kept::Keeper;

impl Keeper {
    /// The mode that this profile had the last time the server gave it.
    pub fn remembered_buffering_mode(&self, stores: &Stores) -> Option<AskMode> {
        let kept = Remembered::BufferingMode.read(stores, &self.settings_key()?);
        AskMode::from_name(&kept.ok()??)
    }

    pub fn remember_buffering_mode(
        &self,
        stores: &Stores,
        mode: AskMode,
    ) -> Result<(), StoreError> {
        let Some(key) = self.settings_key() else {
            return Ok(());
        };
        Remembered::BufferingMode.keep(stores, &key, mode.name())
    }

    /// The mode that counts now. A start never waits for the server's: until that is `known`, the remembered one counts.
    pub fn buffering_mode(&self, stores: &Stores, known: &PlaybackSettings) -> AskMode {
        let mode = &known.buffering_quality_mode;
        let remembered = || self.remembered_buffering_mode(stores);
        (!known.was_read && !mode.known)
            .then(remembered)
            .flatten()
            .unwrap_or(mode.value)
    }

    /// Subtitles look as the console's captions. Off until the viewer turns it on.
    pub fn uses_xbox_captions(&self, stores: &Stores) -> bool {
        let read = |key: String| Remembered::SubtitlesMatchDevice.read(stores, &key);
        let kept = self.settings_key().map(read);
        matches!(kept, Some(Ok(Some(value))) if value == "1")
    }

    /// False: there is nobody to keep it for.
    pub fn keep_uses_xbox_captions(&self, stores: &Stores, uses: bool) -> Result<bool, StoreError> {
        let Some(key) = self.settings_key() else {
            return Ok(false);
        };
        Remembered::SubtitlesMatchDevice.keep(stores, &key, if uses { "1" } else { "0" })?;
        Ok(true)
    }
}

/// A read of the settings that the player goes by, for whoever acts when it is made.
pub struct ReadForPlayer {
    session: Arc<ApiSession>,
    keeper: Keeper,
    /// [`KnownSettings::viewer`](bale_core::viewer_settings::KnownSettings::viewer).
    viewer: u64,
}

impl ReadForPlayer {
    pub fn new(session: Arc<ApiSession>) -> Self {
        Self {
            keeper: Keeper::of(&session),
            viewer: session.memory.settings.viewer(),
            session,
        }
    }

    /// Takes as long as the server does. Then this Xbox has the mode for the next start before a read. A server without that
    /// setting plays as it is by default, so nothing is remembered of it.
    pub fn read(&self, stores: &Stores) -> Result<(), ApiError> {
        let settings = &self.session.memory.settings;
        let read = |api: bale_core::api::Api| settings.read_playback(api, self.viewer);
        self.session.with_login(&Stop::default(), read)?;
        let known = settings.known();
        let mode = &known.playback.buffering_quality_mode;
        if known.viewer == self.viewer && mode.known {
            // The session has it, whether or not the store takes it.
            _ = self.keeper.remember_buffering_mode(stores, mode.value);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
