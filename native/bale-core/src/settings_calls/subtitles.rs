//! How subtitles are chosen and drawn.

use serde::Serialize;
use serde_json::Value;

use super::{Fields, Setting, effective, row};
use crate::api::{Api, ApiError};
use crate::dotnet::{is_blank, trim_lower};
use crate::setting_value::boolean;
use crate::subtitle_appearance::{Appearance, from_wire, supports_text_opacity};

// All of them came with the first settings manifest, so no server answers 404 for them.
const LANGUAGE: &str = "playback.subtitle_language";
const MODE: &str = "playback.subtitle_mode";
const SHOW_FORCED: &str = "playback.show_forced_subtitles";
const APPEARANCE: &str = "playback.subtitle_appearance";

#[derive(Debug, PartialEq, Serialize)]
pub struct SubtitleSettings {
    /// A language tag; empty for no preference.
    language: String,
    /// The languages seen in the library.
    suggestions: Vec<String>,
    mode: &'static str,
    show_forced: bool,
    appearance: Setting<Appearance>,
    /// An older server refuses an appearance with `textOpacity`.
    text_opacity_supported: bool,
}

pub fn subtitles(api: Api) -> Result<SubtitleSettings, ApiError> {
    let answer = effective(api, &[LANGUAGE, MODE, SHOW_FORCED, APPEARANCE])?;
    let answer = Fields::read(&answer)?;
    let rows = answer.list("items");
    let suggestions: Option<Vec<Value>> =
        row(&rows, LANGUAGE).and_then(|row| row.get("suggested_values"));
    let suggestions = suggestions.iter().flatten().filter_map(Value::as_str);
    let appearance = |stored: &Value| Some(from_wire(stored));
    Ok(SubtitleSettings {
        language: Setting::of(&rows, LANGUAGE, String::new(), language).value,
        suggestions: suggestions
            .filter(|text| !is_blank(Some(text)))
            .map(str::to_owned)
            .collect(),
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

/// A language tag, not what clients stored for none (LanguageOptions.isPreservableTag).
fn language(value: &Value) -> Option<String> {
    let tag = value.as_str()?.trim();
    let mut parts = tag.split(['-', '_']);
    let primary = parts.next()?;
    let is_tag = matches!(primary.len(), 2..=3)
        && primary.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|part| {
            matches!(part.len(), 1..=8) && part.bytes().all(|b| b.is_ascii_alphanumeric())
        });
    let is_none = ["off", "und"]
        .iter()
        .any(|none| tag.eq_ignore_ascii_case(none));
    (is_tag && !is_none).then(|| tag.to_owned())
}
