//! The settings the player uses.

use serde::Serialize;
use serde_json::Value;

use super::{Fields, Setting, effective};
use crate::api::{Api, ApiError};
use crate::playback_up_next::{PROMPT_DEFAULT_SECONDS, clamp_prompt_seconds};
use crate::setting_value::{boolean, integer};

const AUTO_PLAY_NEXT: &str = "playback.auto_play_next";
const NEXT_UP_PROMPT_SECONDS: &str = "playback.next_up_prompt_seconds";
const INTRO_SKIP_MODE: &str = "playback.intro_skip_mode";
const AUTO_SKIP_CREDITS: &str = "playback.auto_skip_credits";
const BUFFERING_QUALITY_MODE: &str = "playback.buffering_quality_mode";

/// All of them predate the v2 settings API (auto-play, the Show Next Up lead and Skip Credits came with the first
/// manifest, Skip Intros with revision 7), so no server answers 404 for them.
const ALWAYS_KNOWN: [&str; 4] = [
    AUTO_PLAY_NEXT,
    NEXT_UP_PROMPT_SECONDS,
    INTRO_SKIP_MODE,
    AUTO_SKIP_CREDITS,
];

#[derive(Debug, PartialEq, Serialize)]
pub struct PlaybackSettings {
    auto_play_next: Setting<bool>,
    next_up_prompt_seconds: Setting<i32>,
    intro_skip_mode: Setting<&'static str>,
    auto_skip_credits: Setting<bool>,
    /// None on a server without the setting.
    buffering_quality_mode: Option<Setting<&'static str>>,
}

pub fn playback(api: Api) -> Result<PlaybackSettings, ApiError> {
    let keys = [&ALWAYS_KNOWN[..], &[BUFFERING_QUALITY_MODE]].concat();
    let (answer, has_buffering_mode) = match effective(api, &keys) {
        Err(ApiError::Refused(refusal)) if refusal.status == 404 => {
            (effective(api, &ALWAYS_KNOWN)?, false)
        }
        answer => (answer?, true),
    };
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
        buffering_quality_mode: has_buffering_mode
            .then(|| Setting::of(&rows, BUFFERING_QUALITY_MODE, "always", mode)),
    })
}

/// What to do at an intro, and when playback keeps buffering.
fn mode(value: &Value) -> Option<&'static str> {
    ["never", "ask", "always"]
        .into_iter()
        .find(|mode| value == mode)
}
