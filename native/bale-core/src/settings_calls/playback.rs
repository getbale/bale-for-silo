//! The settings the player uses.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::languages::{language, suggestions};
use super::{Fields, Setting, effective, is_unknown_setting};
use crate::api::{Api, ApiError};
use crate::playback_up_next::{PROMPT_DEFAULT_SECONDS, clamp_prompt_seconds};
use crate::setting_value::{boolean, integer};

pub const NEXT_UP_ENABLED: &str = "playback.next_up_enabled";
pub const AUTO_PLAY_NEXT: &str = "playback.auto_play_next";
pub const NEXT_UP_PROMPT_SECONDS: &str = "playback.next_up_prompt_seconds";
pub const INTRO_SKIP_MODE: &str = "playback.intro_skip_mode";
pub const AUTO_SKIP_CREDITS: &str = "playback.auto_skip_credits";
pub const AUDIO_LANGUAGE: &str = "playback.audio_language";
pub const BUFFERING_QUALITY_MODE: &str = "playback.buffering_quality_mode";

/// All of them predate the v2 settings API (Skip Intros came with the manifest's revision 7, the others with the first
/// one), so every server knows them.
const ALWAYS_KNOWN: [&str; 5] = [
    AUTO_PLAY_NEXT,
    NEXT_UP_PROMPT_SECONDS,
    INTRO_SKIP_MODE,
    AUTO_SKIP_CREDITS,
    AUDIO_LANGUAGE,
];

/// The value that stands for each title's original language.
pub const ORIGINAL_LANGUAGE: &str = "x-silo-original";

/// The manifest's revision since which no audio language means the title's original one.
const ORIGINAL_LANGUAGE_REVISION: i64 = 35;

/// What older servers don't know, the oldest first.
const NEWER: [&str; 2] = [BUFFERING_QUALITY_MODE, NEXT_UP_ENABLED];

/// What to do at an intro, and when playback keeps buffering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AskMode {
    Never,
    Ask,
    Always,
}

impl AskMode {
    /// As the server spells it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Ask => "ask",
            Self::Always => "always",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let modes = [Self::Never, Self::Ask, Self::Always];
        modes.into_iter().find(|mode| mode.name() == name)
    }
}

/// The default is what counts before a read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlaybackSettings {
    pub auto_play_next: Setting<bool>,
    pub next_up_prompt_seconds: Setting<i32>,
    pub intro_skip_mode: Setting<AskMode>,
    pub auto_skip_credits: Setting<bool>,
    /// What the server picks each file's audio track by. Empty for the title's original language, or for the file's own
    /// default on a server from before that.
    pub audio_language: Setting<String>,
    pub audio_language_suggestions: Vec<String>,
    pub offers_original_language: bool,
    /// Never known on a server without the setting, like `next_up_enabled`.
    pub buffering_quality_mode: Setting<AskMode>,
    pub next_up_enabled: Setting<bool>,
    /// The server has said which settings it knows.
    pub was_read: bool,
}

impl Default for PlaybackSettings {
    fn default() -> Self {
        Self {
            auto_play_next: Setting::unknown(true),
            next_up_prompt_seconds: Setting::unknown(PROMPT_DEFAULT_SECONDS),
            intro_skip_mode: Setting::unknown(AskMode::Ask),
            auto_skip_credits: Setting::unknown(false),
            audio_language: Setting::unknown(String::new()),
            audio_language_suggestions: Vec::new(),
            offers_original_language: false,
            buffering_quality_mode: Setting::unknown(AskMode::Always),
            next_up_enabled: Setting::unknown(true),
            was_read: false,
        }
    }
}

impl PlaybackSettings {
    /// Empty for no preference; None: it was never read.
    pub fn known_audio_language(&self) -> Option<String> {
        let language = &self.audio_language;
        language.known.then(|| language.value.clone())
    }
}

pub fn playback(api: Api) -> Result<PlaybackSettings, ApiError> {
    let (answer, newer) = known(api)?;
    let has = |key| newer.contains(&key);
    let answer = Fields::read(&answer)?;
    let rows = answer.list("items");
    let revision: Option<i64> = answer.get("revision");
    let seconds = |value: &Value| integer(value).map(clamp_prompt_seconds);
    Ok(PlaybackSettings {
        auto_play_next: Setting::of(&rows, AUTO_PLAY_NEXT, true, boolean),
        next_up_prompt_seconds: Setting::of(
            &rows,
            NEXT_UP_PROMPT_SECONDS,
            PROMPT_DEFAULT_SECONDS,
            seconds,
        ),
        intro_skip_mode: Setting::of(&rows, INTRO_SKIP_MODE, AskMode::Ask, mode),
        auto_skip_credits: Setting::of(&rows, AUTO_SKIP_CREDITS, false, boolean),
        audio_language: Setting::of(&rows, AUDIO_LANGUAGE, String::new(), language),
        audio_language_suggestions: suggestions(&rows, AUDIO_LANGUAGE),
        offers_original_language: revision.is_some_and(|it| it >= ORIGINAL_LANGUAGE_REVISION),
        buffering_quality_mode: if has(BUFFERING_QUALITY_MODE) {
            Setting::of(&rows, BUFFERING_QUALITY_MODE, AskMode::Always, mode)
        } else {
            Setting::unknown(AskMode::Always)
        },
        next_up_enabled: if has(NEXT_UP_ENABLED) {
            Setting::of(&rows, NEXT_UP_ENABLED, true, boolean)
        } else {
            Setting::unknown(true)
        },
        was_read: true,
    })
}

/// The answer for every setting this server knows, and which of the [`NEWER`] ones those are.
fn known(api: Api) -> Result<(Vec<u8>, &'static [&'static str]), ApiError> {
    let mut newer = &NEWER[..];
    loop {
        match (effective(api, &[&ALWAYS_KNOWN, newer].concat()), newer) {
            (Err(error), [older @ .., _]) if is_unknown_setting(&error) => newer = older,
            (answer, _) => return Ok((answer?, newer)),
        }
    }
}

fn mode(value: &Value) -> Option<AskMode> {
    AskMode::deserialize(value).ok()
}
