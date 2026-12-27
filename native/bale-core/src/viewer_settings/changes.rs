//! What the viewer changes. The playback settings are stored for this device, and "Use profile setting" removes that value
//! and reads again. The subtitle settings are the profile's: a stored one is read again, because a value of this device may
//! outrank it, and when only that read fails the stored value stays.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{State, ViewerSettings};
use crate::api::{Api, ApiError};
use crate::page_calls::unless_ended;
use crate::playback_up_next::clamp_prompt_seconds;
use crate::settings_calls::playback::{
    AUDIO_LANGUAGE, AUTO_PLAY_NEXT, AUTO_SKIP_CREDITS, BUFFERING_QUALITY_MODE, INTRO_SKIP_MODE,
    NEXT_UP_ENABLED, NEXT_UP_PROMPT_SECONDS, ORIGINAL_LANGUAGE,
};
use crate::settings_calls::subtitles::{APPEARANCE, LANGUAGE, MODE, SHOW_FORCED};
use crate::settings_calls::{AskMode, Scope, Setting, SubtitleMode, clear, write};
use crate::subtitle_appearance::Appearance;

/// What happens when an episode ends: one choice for `playback.next_up_enabled` and `playback.auto_play_next`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextEpisodeMode {
    /// The next episode starts after a countdown.
    AutoPlay,
    /// The Up Next card waits for the viewer.
    Ask,
    /// No card: the player closes at the end. Only a server that knows `playback.next_up_enabled` has it.
    Off,
}

/// None: the profile's setting counts again.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    NextEpisode(Option<NextEpisodeMode>),
    NextUpPromptSeconds(Option<i32>),
    IntroSkipMode(Option<AskMode>),
    AutoSkipCredits(Option<bool>),
    /// A language tag, or [`ORIGINAL_LANGUAGE`].
    AudioLanguage(Option<String>),
    BufferingQualityMode(Option<AskMode>),
    /// A language tag; empty for no preference.
    SubtitleLanguage(String),
    SubtitleMode(SubtitleMode),
    ShowForcedSubtitles(bool),
    /// Of the profile, or of this device while it has an appearance of its own.
    SubtitleAppearance(Appearance),
    /// True: the appearance becomes this device's own. False: the profile's counts again.
    AppearanceOfThisDevice(bool),
}

impl ViewerSettings {
    /// Stores the change on the server and shows it. Nothing is sent for a viewer who left; the error is then `Stopped`.
    pub fn change(&self, api: Api, viewer: u64, change: &Change) -> Result<(), ApiError> {
        drop(self.of(viewer)?);
        let call = Changing {
            settings: self,
            api,
            viewer,
        };
        match change {
            Change::NextEpisode(mode) => call.next_episode(*mode),
            Change::NextUpPromptSeconds(seconds) => {
                let seconds = seconds.map(clamp_prompt_seconds_of);
                call.for_this_device(NEXT_UP_PROMPT_SECONDS, seconds, |state, value| {
                    state.known.playback.next_up_prompt_seconds = value;
                })
            }
            Change::IntroSkipMode(mode) => {
                call.for_this_device(INTRO_SKIP_MODE, *mode, |state, value| {
                    state.known.playback.intro_skip_mode = value;
                })
            }
            Change::AutoSkipCredits(on) => {
                call.for_this_device(AUTO_SKIP_CREDITS, *on, |state, value| {
                    state.known.playback.auto_skip_credits = value;
                })
            }
            Change::AudioLanguage(language) => {
                call.for_this_device(AUDIO_LANGUAGE, language.clone(), |state, mut value| {
                    if value.value == ORIGINAL_LANGUAGE {
                        value.value.clear();
                    }
                    state.known.playback.audio_language = value;
                })
            }
            Change::BufferingQualityMode(mode) => {
                call.for_this_device(BUFFERING_QUALITY_MODE, *mode, |state, value| {
                    state.known.playback.buffering_quality_mode = value;
                })
            }
            Change::SubtitleLanguage(language) => call.subtitle_language(language.trim()),
            Change::SubtitleMode(mode) => call.of_the_profile(MODE, json!(mode), |state| {
                store(&mut state.known.subtitles.mode, *mode);
            }),
            Change::ShowForcedSubtitles(on) => {
                call.of_the_profile(SHOW_FORCED, json!(on), |state| {
                    store(&mut state.known.subtitles.show_forced, *on);
                })
            }
            Change::SubtitleAppearance(appearance) => {
                call.appearance(appearance.clone().sanitized())
            }
            Change::AppearanceOfThisDevice(true) => call.keep_appearance_on_this_device(),
            Change::AppearanceOfThisDevice(false) => call.use_the_profiles_appearance(),
        }
    }
}

/// Whether this device has a value of its own shows after the read that follows.
fn store<T>(setting: &mut Setting<T>, value: T) {
    setting.value = value;
    setting.known = true;
}

fn clamp_prompt_seconds_of(seconds: i32) -> i32 {
    clamp_prompt_seconds(seconds.into())
}

struct Changing<'a> {
    settings: &'a ViewerSettings,
    api: Api<'a>,
    viewer: u64,
}

impl Changing<'_> {
    /// Stores `value`, then shows it.
    fn write(
        &self,
        key: &'static str,
        scope: Scope,
        value: &Value,
        show: impl FnOnce(&mut State),
    ) -> Result<(), ApiError> {
        write(self.api, key, scope, value)?;
        self.note(key, show)
    }

    fn remove(&self, key: &'static str, scope: Scope) -> Result<(), ApiError> {
        clear(self.api, key, scope)?;
        self.note(key, |_| {})
    }

    fn note(&self, key: &'static str, show: impl FnOnce(&mut State)) -> Result<(), ApiError> {
        self.settings.update(self.api, self.viewer, |state| {
            state.note_change(key);
            show(state);
        })
    }

    fn for_this_device<T: Serialize>(
        &self,
        key: &'static str,
        value: Option<T>,
        show: impl FnOnce(&mut State, Setting<T>),
    ) -> Result<(), ApiError> {
        let Some(value) = value else {
            self.remove(key, Scope::Device)?;
            return self.settings.read_playback(self.api, self.viewer);
        };
        self.write(key, Scope::Device, &json!(value), |state| {
            show(state, Setting::of_this_device(value));
        })
    }

    /// The key that decides goes last, or first for Off, so that a failure in between leaves the old mode or the new one.
    fn next_episode(&self, mode: Option<NextEpisodeMode>) -> Result<(), ApiError> {
        let offers_off = self.settings.known().playback.next_up_enabled.known;
        let set_enabled = |on: bool| {
            self.write(NEXT_UP_ENABLED, Scope::Device, &json!(on), |state| {
                state.known.playback.next_up_enabled = Setting::of_this_device(on);
            })
        };
        let set_auto_play = |on: bool| {
            self.write(AUTO_PLAY_NEXT, Scope::Device, &json!(on), |state| {
                state.known.playback.auto_play_next = Setting::of_this_device(on);
            })
        };
        match mode {
            Some(NextEpisodeMode::Off) if !offers_off => Ok(()),
            Some(NextEpisodeMode::Off) => {
                set_enabled(false)?;
                set_auto_play(false)
            }
            Some(mode) => {
                set_auto_play(mode == NextEpisodeMode::AutoPlay)?;
                if offers_off {
                    set_enabled(true)
                } else {
                    Ok(())
                }
            }
            None => {
                if offers_off {
                    self.remove(NEXT_UP_ENABLED, Scope::Device)?;
                }
                self.remove(AUTO_PLAY_NEXT, Scope::Device)?;
                self.settings.read_playback(self.api, self.viewer)
            }
        }
    }

    /// The server takes no empty tag: no preference is no value.
    fn subtitle_language(&self, tag: &str) -> Result<(), ApiError> {
        let show = |state: &mut State| {
            store(&mut state.known.subtitles.language, tag.to_owned());
        };
        if tag.is_empty() {
            clear(self.api, LANGUAGE, Scope::Profile)?;
            self.note(LANGUAGE, show)?;
            return self.read_subtitles_again();
        }
        self.of_the_profile(LANGUAGE, json!(tag), show)
    }

    fn of_the_profile(
        &self,
        key: &'static str,
        value: Value,
        show: impl FnOnce(&mut State),
    ) -> Result<(), ApiError> {
        self.write(key, Scope::Profile, &value, show)?;
        self.read_subtitles_again()
    }

    /// The change is stored: a failure of this read says nothing about it.
    fn read_subtitles_again(&self) -> Result<(), ApiError> {
        unless_ended(self.settings.read_subtitles(self.api, self.viewer)).map(drop)
    }

    fn appearance(&self, appearance: Appearance) -> Result<(), ApiError> {
        let known = self.settings.known().subtitles;
        let scope = if known.appearance.device_override {
            Scope::Device
        } else {
            Scope::Profile
        };
        let wire = appearance.to_wire(known.text_opacity_supported);
        self.write(APPEARANCE, scope, &wire, |state| {
            store(&mut state.known.subtitles.appearance, appearance);
        })
    }

    fn keep_appearance_on_this_device(&self) -> Result<(), ApiError> {
        let known = self.settings.known().subtitles;
        let appearance = known.appearance.value.sanitized();
        let wire = appearance.to_wire(known.text_opacity_supported);
        self.write(APPEARANCE, Scope::Device, &wire, |state| {
            state.known.subtitles.appearance = Setting::of_this_device(appearance);
        })
    }

    fn use_the_profiles_appearance(&self) -> Result<(), ApiError> {
        clear(self.api, APPEARANCE, Scope::Device)?;
        self.note(APPEARANCE, |state| {
            state.known.subtitles.appearance.device_override = false;
        })?;
        self.read_subtitles_again()
    }
}
