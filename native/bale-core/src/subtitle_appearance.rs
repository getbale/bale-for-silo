//! `SubtitleAppearance` (playback.subtitle_appearance): sparse decoding over the contract default,
//! sanitizing, the schema's hex colour and font family checks, and the object a write sends.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::setting_value::{boolean, integer};

/// Contract revision 14 added textOpacity.
pub const TEXT_OPACITY_REVISION: i64 = 14;

/// The manifest's default value.
pub const DEFAULT_FONT_SIZE: &str = "large";
pub const DEFAULT_FONT_FAMILY: &str = "sans-serif";
pub const DEFAULT_FONT_COLOR: &str = "#ffffff";
pub const DEFAULT_TEXT_OPACITY: i32 = 100;
pub const DEFAULT_BACKGROUND_COLOR: &str = "#000000";
pub const DEFAULT_BACKGROUND_STYLE: &str = "box";
pub const DEFAULT_BACKGROUND_OPACITY: i32 = 75;
pub const DEFAULT_TEXT_OUTLINE_COLOR: &str = "#000000";
pub const DEFAULT_POSITION: &str = "bottom";

/// An unknown revision counts as supported.
pub fn supports_text_opacity(contract_revision: Option<i64>) -> bool {
    contract_revision.is_none_or(|revision| revision >= TEXT_OPACITY_REVISION)
}

/// `#` and six hex digits, in small letters. One newline at the end is allowed, as stored values
/// may have it.
pub fn hex(value: Option<&str>) -> Option<String> {
    let value = value?;
    let body = value.strip_suffix('\n').unwrap_or(value);
    let digits = body.strip_prefix('#')?;
    (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}

fn family_excluded(c: char) -> bool {
    c <= '\u{1f}'
        || matches!(
            c,
            '"' | '\'' | '(' | ')' | '{' | '}' | ';' | ':' | ',' | '\\' | '/'
        )
}

/// 1–64 UTF-16 units, no control characters, quotes, separators or brackets, no leading space. One
/// final `\n` is allowed and counts towards the length.
fn valid_family(value: Option<&str>) -> bool {
    let Some(value) = value else { return false };
    let length = value.encode_utf16().count();
    if length == 0 || length > 64 {
        return false;
    }
    let body = value.strip_suffix('\n').unwrap_or(value);
    let mut chars = body.chars();
    match chars.next() {
        Some(first) if !family_excluded(first) && first != ' ' => {
            chars.all(|c| !family_excluded(c))
        }
        _ => false,
    }
}

/// The red, green and blue of a #rrggbb colour; anything else reads as black.
pub fn rgb(value: &str) -> [u8; 3] {
    let value = hex(Some(value)).unwrap_or_else(|| DEFAULT_BACKGROUND_COLOR.to_owned());
    let packed = u32::from_str_radix(&value[1..7], 16).unwrap_or(0);
    [(packed >> 16) as u8, (packed >> 8) as u8, packed as u8]
}

/// The fields that are checked and corrected; the caller keeps the enums and the outline flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sanitizable {
    pub font_family: String,
    pub font_color: String,
    pub background_color: String,
    pub text_outline_color: String,
    pub background_opacity: i32,
    pub text_opacity: i32,
}

pub fn sanitized(value: Sanitizable) -> Sanitizable {
    Sanitizable {
        font_family: if valid_family(Some(&value.font_family)) {
            value.font_family
        } else {
            DEFAULT_FONT_FAMILY.to_owned()
        },
        font_color: hex(Some(&value.font_color)).unwrap_or_else(|| DEFAULT_FONT_COLOR.to_owned()),
        background_color: hex(Some(&value.background_color))
            .unwrap_or_else(|| DEFAULT_BACKGROUND_COLOR.to_owned()),
        text_outline_color: hex(Some(&value.text_outline_color))
            .unwrap_or_else(|| DEFAULT_TEXT_OUTLINE_COLOR.to_owned()),
        background_opacity: value.background_opacity.clamp(0, 100),
        text_opacity: value.text_opacity.clamp(1, 100),
    }
}

/// The complete appearance in wire spelling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Appearance {
    pub font_size: String,
    pub font_family: String,
    pub font_color: String,
    pub text_opacity: i32,
    pub background_color: String,
    pub background_style: String,
    pub background_opacity: i32,
    pub text_outline: bool,
    pub text_outline_color: String,
    pub position: String,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            font_size: DEFAULT_FONT_SIZE.to_owned(),
            font_family: DEFAULT_FONT_FAMILY.to_owned(),
            font_color: DEFAULT_FONT_COLOR.to_owned(),
            text_opacity: DEFAULT_TEXT_OPACITY,
            background_color: DEFAULT_BACKGROUND_COLOR.to_owned(),
            background_style: DEFAULT_BACKGROUND_STYLE.to_owned(),
            background_opacity: DEFAULT_BACKGROUND_OPACITY,
            text_outline: false,
            text_outline_color: DEFAULT_TEXT_OUTLINE_COLOR.to_owned(),
            position: DEFAULT_POSITION.to_owned(),
        }
    }
}

impl Appearance {
    pub fn sanitized(self) -> Self {
        let safe = sanitized(Sanitizable {
            font_family: self.font_family,
            font_color: self.font_color,
            background_color: self.background_color,
            text_outline_color: self.text_outline_color,
            background_opacity: self.background_opacity,
            text_opacity: self.text_opacity,
        });
        Self {
            font_family: safe.font_family,
            font_color: safe.font_color,
            background_color: safe.background_color,
            text_outline_color: safe.text_outline_color,
            background_opacity: safe.background_opacity,
            text_opacity: safe.text_opacity,
            ..self
        }
    }

    /// The object a write sends. A server that doesn't know `textOpacity` refuses an object with it.
    pub fn to_wire(&self, with_text_opacity: bool) -> Value {
        let mut wire = json!({
            "fontSize": self.font_size,
            "fontFamily": self.font_family,
            "fontColor": self.font_color,
            "backgroundColor": self.background_color,
            "backgroundStyle": self.background_style,
            "backgroundOpacity": self.background_opacity,
            "textOutline": self.text_outline,
            "textOutlineColor": self.text_outline_color,
            "position": self.position,
        });
        if with_text_opacity {
            wire["textOpacity"] = self.text_opacity.into();
        }
        wire
    }
}

fn known(value: &str, names: &[&str]) -> bool {
    names.contains(&value)
}

/// Each present and valid property of the stored object replaces the default's; anything else keeps the
/// default's.
pub fn from_wire(stored: &Value) -> Appearance {
    let mut appearance = Appearance::default();
    let text = |name| stored.get(name)?.as_str();
    let number = |name| stored.get(name).and_then(integer);
    if let Some(size) = text("fontSize")
        && known(size, &["small", "medium", "large", "xlarge", "xxlarge"])
    {
        appearance.font_size = size.to_owned();
    }
    if let Some(family) = text("fontFamily")
        && valid_family(Some(family))
    {
        appearance.font_family = family.to_owned();
    }
    if let Some(color) = hex(text("fontColor")) {
        appearance.font_color = color;
    }
    if let Some(color) = hex(text("backgroundColor")) {
        appearance.background_color = color;
    }
    if let Some(style) = text("backgroundStyle")
        && known(style, &["none", "box", "shadow", "outline"])
    {
        appearance.background_style = style.to_owned();
    }
    if let Some(opacity) = number("backgroundOpacity") {
        appearance.background_opacity = opacity.clamp(0, 100) as i32;
    }
    if let Some(opacity) = number("textOpacity") {
        appearance.text_opacity = opacity.clamp(1, 100) as i32;
    }
    if let Some(outline) = stored.get("textOutline").and_then(boolean) {
        appearance.text_outline = outline;
    }
    if let Some(color) = hex(text("textOutlineColor")) {
        appearance.text_outline_color = color;
    }
    if let Some(position) = text("position")
        && known(position, &["bottom", "lower-third", "top"])
    {
        appearance.position = position.to_owned();
    }
    appearance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_follows_the_dotnet_regex() {
        assert_eq!(hex(Some("#ABCdef")).as_deref(), Some("#abcdef"));
        assert_eq!(hex(Some("#abcdef\n")).as_deref(), Some("#abcdef\n"));
        assert_eq!(hex(Some("#abcdef\n\n")), None);
        assert_eq!(hex(Some("#abcde")), None);
        assert_eq!(hex(Some("abcdefa")), None);
        assert_eq!(hex(Some("#abcdeg")), None);
        assert_eq!(hex(Some("#１２３４５６")), None);
        assert_eq!(hex(None), None);
    }

    #[test]
    fn family_rules() {
        assert!(valid_family(Some("sans-serif")));
        assert!(valid_family(Some("Noto Sans")));
        assert!(valid_family(Some("Arial\n")));
        assert!(!valid_family(Some("\n")));
        assert!(!valid_family(Some(" Arial")));
        assert!(!valid_family(Some("")));
        assert!(!valid_family(Some("a\"b")));
        assert!(!valid_family(Some("a\tb")));
        assert!(valid_family(Some(&"a".repeat(64))));
        assert!(!valid_family(Some(&"a".repeat(65))));
        // UTF-16 length: 32 surrogate pairs fit, 33 do not.
        assert!(valid_family(Some(&"😀".repeat(32))));
        assert!(!valid_family(Some(&"😀".repeat(33))));
        assert!(!valid_family(None));
    }

    #[test]
    fn rgb_reads_channels_and_falls_back_to_black() {
        assert_eq!(rgb("#102030"), [0x10, 0x20, 0x30]);
        assert_eq!(rgb("#FFfF00\n"), [255, 255, 0]);
        assert_eq!(rgb("red"), [0, 0, 0]);
    }

    #[test]
    fn text_opacity_support() {
        assert!(supports_text_opacity(None));
        assert!(supports_text_opacity(Some(14)));
        assert!(!supports_text_opacity(Some(13)));
    }

    #[test]
    fn sparse_decode_keeps_defaults_for_bad_fields() {
        let appearance = from_wire(&json!({
            "fontSize": "xxlarge",
            "fontColor": 3,
            "backgroundOpacity": " -5 \u{0}",
            "textOpacity": 12.5,
            "textOutline": "\u{a0}TRUE\u{0}",
            "position": "middle",
            "backgroundStyle": null,
        }));
        assert_eq!(appearance.font_size, "xxlarge");
        assert_eq!(appearance.font_color, DEFAULT_FONT_COLOR);
        assert_eq!(appearance.background_opacity, 0);
        assert_eq!(appearance.text_opacity, 100);
        assert!(appearance.text_outline);
        assert_eq!(appearance.position, "bottom");
        assert_eq!(appearance.background_style, "box");
        for no_object in [json!(null), json!("box"), json!([{ "fontSize": "small" }])] {
            assert_eq!(from_wire(&no_object), Appearance::default());
        }
    }

    #[test]
    fn numbers_clamp_like_math_clamp() {
        let appearance = from_wire(&json!({ "backgroundOpacity": i64::MAX, "textOpacity": 0.0 }));
        assert_eq!(appearance.background_opacity, 100);
        assert_eq!(appearance.text_opacity, 1);
    }

    #[test]
    fn sanitize_replaces_bad_values() {
        let result = sanitized(Sanitizable {
            font_family: "bad;".into(),
            font_color: "#AABBCC".into(),
            background_color: "nope".into(),
            text_outline_color: "#000".into(),
            background_opacity: 101,
            text_opacity: 0,
        });
        assert_eq!(result.font_family, DEFAULT_FONT_FAMILY);
        assert_eq!(result.font_color, "#aabbcc");
        assert_eq!(result.background_color, DEFAULT_BACKGROUND_COLOR);
        assert_eq!(result.text_outline_color, DEFAULT_TEXT_OUTLINE_COLOR);
        assert_eq!((result.background_opacity, result.text_opacity), (100, 1));
    }
}
