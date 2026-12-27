//! The settings of the profile that watches, as they were last known. There is one copy, of which the pages of
//! native/bale-app and the player in C# (`PlaybackSettingsFeed`, `SubtitleSettingsFeed`) read what they need.
//!
//! The defaults count before a read, and a failed read keeps what is known. A stored value counts at once: a read that
//! began before it may still bring the old one, so what it says of that setting is dropped.

mod changes;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::api::{Api, ApiError};
use crate::settings_calls;
use crate::settings_calls::playback::{
    AUDIO_LANGUAGE, AUTO_PLAY_NEXT, AUTO_SKIP_CREDITS, BUFFERING_QUALITY_MODE, INTRO_SKIP_MODE,
    NEXT_UP_ENABLED, NEXT_UP_PROMPT_SECONDS,
};
use crate::settings_calls::subtitles::{APPEARANCE, LANGUAGE, MODE, SHOW_FORCED};

pub use crate::settings_calls::playback::ORIGINAL_LANGUAGE;
pub use crate::settings_calls::{
    AskMode, PlaybackSettings, Setting, SubtitleMode, SubtitleSettings,
};
pub use changes::{Change, NextEpisodeMode};

/// A session's memory of the settings.
#[derive(Clone, Debug, Default)]
pub struct ViewerSettings(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    /// Another number than before says that `state` has other values. Written while `state` is locked.
    version: AtomicU64,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    known: KnownSettings,
    /// How many values were stored or removed for this viewer.
    changes: u64,
    /// The last of those changes of each setting.
    changed: HashMap<&'static str, u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct KnownSettings {
    /// Whose settings these are: every change of account or profile counts it up.
    pub viewer: u64,
    pub playback: PlaybackSettings,
    pub subtitles: SubtitleSettings,
}

/// For a call that C# starts: whose it is.
#[derive(Deserialize)]
pub struct ReadArguments {
    pub viewer: u64,
}

#[derive(Deserialize)]
pub struct ChangeArguments {
    pub viewer: u64,
    pub change: Change,
}

impl ViewerSettings {
    pub fn known(&self) -> KnownSettings {
        self.lock().known.clone()
    }

    /// [`KnownSettings::viewer`].
    pub fn viewer(&self) -> u64 {
        self.lock().known.viewer
    }

    /// The settings and their version, when that is another one than `version`. Version 0 is before the first.
    pub fn changed_since(&self, version: u64) -> Option<(u64, KnownSettings)> {
        // The player asks every tick, so an unchanged version costs no lock.
        if self.0.version.load(Ordering::Acquire) + 1 == version {
            return None;
        }
        let state = self.lock();
        let version = self.0.version.load(Ordering::Acquire) + 1;
        Some((version, state.known.clone()))
    }

    /// Another viewer comes: nothing is known, and what the last one's calls still bring doesn't count.
    pub fn forget(&self) {
        let mut state = self.lock();
        *state = State {
            known: KnownSettings {
                viewer: state.known.viewer + 1,
                ..KnownSettings::default()
            },
            ..State::default()
        };
        self.0.version.fetch_add(1, Ordering::Release);
    }

    /// Reads what the player uses. Nothing is asked for a viewer who left; the error is then `Stopped`.
    pub fn read_playback(&self, api: Api, viewer: u64) -> Result<(), ApiError> {
        let began = self.of(viewer)?.changes;
        let read = settings_calls::playback(api)?;
        self.update(api, viewer, |state| state.keep_playback(read, began))
    }

    /// Reads how subtitles are chosen and drawn. Nothing is asked for a viewer who left; the error is then `Stopped`.
    pub fn read_subtitles(&self, api: Api, viewer: u64) -> Result<(), ApiError> {
        let began = self.of(viewer)?.changes;
        let read = settings_calls::subtitles(api)?;
        self.update(api, viewer, |state| state.keep_subtitles(read, began))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The error is `Stopped` for a viewer who left: the login of the moment may be another profile's.
    fn of(&self, viewer: u64) -> Result<MutexGuard<'_, State>, ApiError> {
        let state = self.lock();
        if state.known.viewer == viewer {
            Ok(state)
        } else {
            Err(ApiError::Stopped)
        }
    }

    /// Takes over what a call brought. It goes unused when another viewer came while the server answered, which is no
    /// failure of the call.
    fn update(
        &self,
        api: Api,
        viewer: u64,
        change: impl FnOnce(&mut State),
    ) -> Result<(), ApiError> {
        if api.stop.is_stopped() {
            return Err(ApiError::Stopped);
        }
        let mut state = self.lock();
        if state.known.viewer != viewer {
            return Ok(());
        }
        let before = state.known.clone();
        change(&mut state);
        if state.known != before {
            self.0.version.fetch_add(1, Ordering::Release);
        }
        Ok(())
    }
}

impl State {
    fn note_change(&mut self, key: &'static str) {
        self.changes += 1;
        self.changed.insert(key, self.changes);
    }

    /// `began`: how many changes there were when the read began.
    fn keep_playback(&mut self, read: PlaybackSettings, began: u64) {
        let known = &mut self.known.playback;
        let counts = |key| self.changed.get(key).is_none_or(|change| *change <= began);
        if counts(AUTO_PLAY_NEXT) {
            known.auto_play_next = read.auto_play_next;
        }
        if counts(NEXT_UP_ENABLED) {
            known.next_up_enabled = read.next_up_enabled;
        }
        if counts(NEXT_UP_PROMPT_SECONDS) {
            known.next_up_prompt_seconds = read.next_up_prompt_seconds;
        }
        if counts(INTRO_SKIP_MODE) {
            known.intro_skip_mode = read.intro_skip_mode;
        }
        if counts(AUTO_SKIP_CREDITS) {
            known.auto_skip_credits = read.auto_skip_credits;
        }
        if counts(AUDIO_LANGUAGE) {
            known.audio_language = read.audio_language;
        }
        if counts(BUFFERING_QUALITY_MODE) {
            known.buffering_quality_mode = read.buffering_quality_mode;
        }
        known.audio_language_suggestions = read.audio_language_suggestions;
        known.offers_original_language = read.offers_original_language;
        known.was_read = read.was_read;
    }

    fn keep_subtitles(&mut self, read: SubtitleSettings, began: u64) {
        let known = &mut self.known.subtitles;
        let counts = |key| self.changed.get(key).is_none_or(|change| *change <= began);
        if counts(LANGUAGE) {
            known.language = read.language;
        }
        if counts(MODE) {
            known.mode = read.mode;
        }
        if counts(SHOW_FORCED) {
            known.show_forced = read.show_forced;
        }
        if counts(APPEARANCE) {
            known.appearance = read.appearance;
        }
        known.suggestions = read.suggestions;
        known.text_opacity_supported = read.text_opacity_supported;
    }
}
