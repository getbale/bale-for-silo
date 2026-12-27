//! How subtitles are chosen and drawn.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::languages::{language, suggestions};
use super::{Fields, Setting, effective};
use crate::api::{Api, ApiError};
use crate::dotnet::trim_lower;
use crate::setting_value::boolean;
use crate::subtitle_appearance::{Appearance, from_wire, supports_text_opacity};

// All of them came with the first settings manifest, so every server knows them.
pub const LANGUAGE: &str = "playback.subtitle_language";
pub const MODE: &str = "playback.subtitle_mode";
pub const SHOW_FORCED: &str = "playback.show_forced_subtitles";
pub const APPEARANCE: &str = "playback.subtitle_appearance";

/// When subtitles turn on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleMode {
    /// Forced ones still show when `show_forced` is on.
    Off,
    /// The preferred language when it differs from the audio's.
    Auto,
    Always,
}

impl SubtitleMode {
    /// As the server spells it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Auto => "auto",
            Self::Always => "always",
        }
    }
}

/// The default is what counts before a read.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SubtitleSettings {
    /// A language tag; empty for no preference.
    pub language: Setting<String>,
    /// The languages seen in the library.
    pub suggestions: Vec<String>,
    pub mode: Setting<SubtitleMode>,
    pub show_forced: Setting<bool>,
    pub appearance: Setting<Appearance>,
    /// An older server refuses an appearance with `textOpacity`.
    pub text_opacity_supported: bool,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            language: Setting::unknown(String::new()),
            suggestions: Vec::new(),
            mode: Setting::unknown(SubtitleMode::Auto),
            show_forced: Setting::unknown(true),
            appearance: Setting::unknown(Appearance::default()),
            text_opacity_supported: true,
        }
    }
}

pub fn subtitles(api: Api) -> Result<SubtitleSettings, ApiError> {
    let answer = effective(api, &[LANGUAGE, MODE, SHOW_FORCED, APPEARANCE])?;
    let answer = Fields::read(&answer)?;
    let rows = answer.list("items");
    let appearance = |stored: &Value| Some(from_wire(stored));
    Ok(SubtitleSettings {
        language: Setting::of(&rows, LANGUAGE, String::new(), language),
        suggestions: suggestions(&rows, LANGUAGE),
        mode: Setting::of(&rows, MODE, SubtitleMode::Auto, mode),
        show_forced: Setting::of(&rows, SHOW_FORCED, true, boolean),
        appearance: Setting::of(&rows, APPEARANCE, Appearance::default(), appearance),
        text_opacity_supported: supports_text_opacity(answer.get("revision")),
    })
}

fn mode(value: &Value) -> Option<SubtitleMode> {
    match trim_lower(value.as_str())?.as_ref() {
        "off" => Some(SubtitleMode::Off),
        "auto" => Some(SubtitleMode::Auto),
        "always" => Some(SubtitleMode::Always),
        _ => None,
    }
}
