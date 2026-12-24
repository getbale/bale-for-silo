//! The settings the player uses.

use serde::Serialize;
use serde_json::Value;

use super::languages::{language, suggestions};
use super::{Fields, Setting, effective, is_unknown_setting};
use crate::api::{Api, ApiError};
use crate::playback_up_next::{PROMPT_DEFAULT_SECONDS, clamp_prompt_seconds};
use crate::setting_value::{boolean, integer};

const NEXT_UP_ENABLED: &str = "playback.next_up_enabled";
const AUTO_PLAY_NEXT: &str = "playback.auto_play_next";
const NEXT_UP_PROMPT_SECONDS: &str = "playback.next_up_prompt_seconds";
const INTRO_SKIP_MODE: &str = "playback.intro_skip_mode";
const AUTO_SKIP_CREDITS: &str = "playback.auto_skip_credits";
const AUDIO_LANGUAGE: &str = "playback.audio_language";
const BUFFERING_QUALITY_MODE: &str = "playback.buffering_quality_mode";

/// All of them predate the v2 settings API (Skip Intros came with the manifest's revision 7, the others with the first
/// one), so every server knows them.
const ALWAYS_KNOWN: [&str; 5] = [
    AUTO_PLAY_NEXT,
    NEXT_UP_PROMPT_SECONDS,
    INTRO_SKIP_MODE,
    AUTO_SKIP_CREDITS,
    AUDIO_LANGUAGE,
];

/// The manifest's revision since which no audio language means the title's original one.
const ORIGINAL_LANGUAGE_REVISION: i64 = 35;

/// What older servers don't know, the oldest first.
const NEWER: [&str; 2] = [BUFFERING_QUALITY_MODE, NEXT_UP_ENABLED];

#[derive(Debug, PartialEq, Serialize)]
pub struct PlaybackSettings {
    auto_play_next: Setting<bool>,
    next_up_prompt_seconds: Setting<i32>,
    intro_skip_mode: Setting<&'static str>,
    auto_skip_credits: Setting<bool>,
    /// What the server picks each file's audio track by. Empty for the title's original language, or for the file's own
    /// default on a server from before that.
    audio_language: Setting<String>,
    audio_language_suggestions: Vec<String>,
    offers_original_language: bool,
    /// None on a server without the setting.
    buffering_quality_mode: Option<Setting<&'static str>>,
    /// None on a server without the setting.
    next_up_enabled: Option<Setting<bool>>,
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
        intro_skip_mode: Setting::of(&rows, INTRO_SKIP_MODE, "ask", mode),
        auto_skip_credits: Setting::of(&rows, AUTO_SKIP_CREDITS, false, boolean),
        audio_language: Setting::of(&rows, AUDIO_LANGUAGE, String::new(), language),
        audio_language_suggestions: suggestions(&rows, AUDIO_LANGUAGE),
        offers_original_language: revision.is_some_and(|it| it >= ORIGINAL_LANGUAGE_REVISION),
        buffering_quality_mode: has(BUFFERING_QUALITY_MODE)
            .then(|| Setting::of(&rows, BUFFERING_QUALITY_MODE, "always", mode)),
        next_up_enabled: has(NEXT_UP_ENABLED)
            .then(|| Setting::of(&rows, NEXT_UP_ENABLED, true, boolean)),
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

/// What to do at an intro, and when playback keeps buffering.
fn mode(value: &Value) -> Option<&'static str> {
    ["never", "ask", "always"]
        .into_iter()
        .find(|mode| value == mode)
}
