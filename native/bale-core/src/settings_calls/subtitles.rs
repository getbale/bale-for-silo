//! How subtitles are chosen and drawn.

use serde::Serialize;
use serde_json::Value;

use super::languages::{language, suggestions};
use super::{Fields, Setting, effective};
use crate::api::{Api, ApiError};
use crate::dotnet::trim_lower;
use crate::setting_value::boolean;
use crate::subtitle_appearance::{Appearance, from_wire, supports_text_opacity};

// All of them came with the first settings manifest, so every server knows them.
const LANGUAGE: &str = "playback.subtitle_language";
const MODE: &str = "playback.subtitle_mode";
const SHOW_FORCED: &str = "playback.show_forced_subtitles";
const APPEARANCE: &str = "playback.subtitle_appearance";

#[derive(Debug, PartialEq, Serialize)]
pub struct SubtitleSettings {
    /// A language tag; empty for no preference.
    pub language: String,
    /// The languages seen in the library.
    pub suggestions: Vec<String>,
    pub mode: &'static str,
    pub show_forced: bool,
    pub appearance: Setting<Appearance>,
    /// An older server refuses an appearance with `textOpacity`.
    pub text_opacity_supported: bool,
}

pub fn subtitles(api: Api) -> Result<SubtitleSettings, ApiError> {
    let answer = effective(api, &[LANGUAGE, MODE, SHOW_FORCED, APPEARANCE])?;
    let answer = Fields::read(&answer)?;
    let rows = answer.list("items");
    let appearance = |stored: &Value| Some(from_wire(stored));
    Ok(SubtitleSettings {
        language: Setting::of(&rows, LANGUAGE, String::new(), language).value,
        suggestions: suggestions(&rows, LANGUAGE),
        mode: Setting::of(&rows, MODE, "auto", mode).value,
        show_forced: Setting::of(&rows, SHOW_FORCED, true, boolean).value,
        appearance: Setting::of(&rows, APPEARANCE, Appearance::default(), appearance),
        text_opacity_supported: supports_text_opacity(answer.get("revision")),
    })
}

fn mode(value: &Value) -> Option<&'static str> {
    let mode = trim_lower(value.as_str())?;
    ["off", "auto", "always"]
        .into_iter()
        .find(|known| mode == *known)
}
