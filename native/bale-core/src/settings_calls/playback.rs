//! The settings the player uses.

use serde::Serialize;
use serde_json::Value;

use super::{Fields, Setting, effective, is_unknown_setting};
use crate::api::{Api, ApiError};
use crate::playback_up_next::{PROMPT_DEFAULT_SECONDS, clamp_prompt_seconds};
use crate::setting_value::{boolean, integer};

const NEXT_UP_ENABLED: &str = "playback.next_up_enabled";
const AUTO_PLAY_NEXT: &str = "playback.auto_play_next";
const NEXT_UP_PROMPT_SECONDS: &str = "playback.next_up_prompt_seconds";
const INTRO_SKIP_MODE: &str = "playback.intro_skip_mode";
const AUTO_SKIP_CREDITS: &str = "playback.auto_skip_credits";
const BUFFERING_QUALITY_MODE: &str = "playback.buffering_quality_mode";

/// All of them predate the v2 settings API (auto-play, the Show Next Up lead and Skip Credits came with the first
/// manifest, Skip Intros with revision 7), so every server knows them.
const ALWAYS_KNOWN: [&str; 4] = [
    AUTO_PLAY_NEXT,
    NEXT_UP_PROMPT_SECONDS,
    INTRO_SKIP_MODE,
    AUTO_SKIP_CREDITS,
];

/// What older servers don't know, the oldest first.
const NEWER: [&str; 2] = [BUFFERING_QUALITY_MODE, NEXT_UP_ENABLED];

#[derive(Debug, PartialEq, Serialize)]
pub struct PlaybackSettings {
    auto_play_next: Setting<bool>,
    next_up_prompt_seconds: Setting<i32>,
    intro_skip_mode: Setting<&'static str>,
    auto_skip_credits: Setting<bool>,
    /// None on a server without the setting.
    buffering_quality_mode: Option<Setting<&'static str>>,
    /// None on a server without the setting.
    next_up_enabled: Option<Setting<bool>>,
}

pub fn playback(api: Api) -> Result<PlaybackSettings, ApiError> {
    let (answer, newer) = known(api)?;
    let has = |key| newer.contains(&key);
    let rows = Fields::read(&answer)?.list("items");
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
