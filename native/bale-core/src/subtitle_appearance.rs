//! `SubtitleAppearance` (playback.subtitle_appearance): sparse decoding over the contract default,
//! sanitizing, and the schema's hex colour and font family checks. C# keeps the record, its enums,
//! the Kiota node types and building the write object.

use serde::{Deserialize, Serialize};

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

/// .NET `Regex("^#[0-9a-fA-F]{6}$")` then `ToLowerInvariant`: `$` also matches before a final `\n`.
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

/// 1–64 UTF-16 units, no control characters, quotes, separators or brackets, no leading space
/// (.NET's `$` also accepts one final `\n`, which still counts towards the length).
pub fn valid_family(value: Option<&str>) -> bool {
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

/// The fields `Sanitized()` changes; C# keeps the enums and the outline flag.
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

/// One stored property as C# saw its Kiota node. `Whole` is an `UntypedDecimal` already reduced by C#
/// (integral value clamped to a long, else null); `Other` is any other node type.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "t", content = "v", rename_all = "snake_case")]
pub enum WireNode {
    String(String),
    Bool(bool),
    Integer(i64),
    Whole(Option<i64>),
    Other,
}

/// The complete appearance in wire spelling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

fn text(node: Option<&WireNode>) -> Option<&str> {
    match node {
        Some(WireNode::String(value)) => Some(value),
        _ => None,
    }
}

/// .NET `char.IsWhiteSpace`.
fn dotnet_white_space(c: char) -> bool {
    matches!(c, '\u{9}'..='\u{d}' | ' ' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

/// .NET `bool.TryParse`: "true"/"false" ignoring case, trimming white space and NULs at both ends.
pub fn dotnet_parse_bool(value: &str) -> Option<bool> {
    let trimmed = value.trim_matches(|c| dotnet_white_space(c) || c == '\0');
    if trimmed.eq_ignore_ascii_case("true") {
        Some(true)
    } else if trimmed.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// .NET `long.TryParse(NumberStyles.Integer, InvariantCulture)`: optional ASCII white space around,
/// one leading '+' or '-', decimal digits, trailing NULs allowed; overflow fails.
pub fn dotnet_parse_long(value: &str) -> Option<i64> {
    let ws = |c: char| matches!(c, '\u{9}'..='\u{d}' | ' ');
    let value = value.trim_end_matches('\0');
    let value = value.trim_start_matches(ws).trim_end_matches(ws);
    let (negative, digits) = match value.as_bytes().first() {
        Some(b'-') => (true, &value[1..]),
        Some(b'+') => (false, &value[1..]),
        _ => (false, value),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut total: i128 = 0;
    for b in digits.bytes() {
        total = total * 10 + i128::from(b - b'0');
        if total > i128::from(i64::MAX) + 1 {
            return None;
        }
    }
    i64::try_from(if negative { -total } else { total }).ok()
}

fn boolean(node: Option<&WireNode>) -> Option<bool> {
    match node? {
        WireNode::Bool(value) => Some(*value),
        WireNode::String(value) => dotnet_parse_bool(value),
        _ => None,
    }
}

fn integer(node: Option<&WireNode>) -> Option<i64> {
    match node? {
        WireNode::Integer(value) => Some(*value),
        WireNode::Whole(value) => *value,
        WireNode::String(value) => dotnet_parse_long(value),
        _ => None,
    }
}

fn known(value: &str, names: &[&str]) -> bool {
    names.contains(&value)
}

/// Each present and valid property replaces the default's; anything else keeps the default's.
/// `None` is a node that is not an object.
pub fn from_wire(fields: Option<&serde_json::Map<String, serde_json::Value>>) -> Appearance {
    let mut appearance = Appearance::default();
    let Some(fields) = fields else {
        return appearance;
    };
    let get = |name: &str| -> Option<WireNode> {
        fields
            .get(name)
            .map(|value| serde_json::from_value(value.clone()).unwrap_or(WireNode::Other))
    };
    if let Some(size) = text(get("fontSize").as_ref())
        && known(size, &["small", "medium", "large", "xlarge", "xxlarge"])
    {
        appearance.font_size = size.to_owned();
    }
    if let Some(family) = text(get("fontFamily").as_ref())
        && valid_family(Some(family))
    {
        appearance.font_family = family.to_owned();
    }
    if let Some(color) = hex(text(get("fontColor").as_ref())) {
        appearance.font_color = color;
    }
    if let Some(color) = hex(text(get("backgroundColor").as_ref())) {
        appearance.background_color = color;
    }
    if let Some(style) = text(get("backgroundStyle").as_ref())
        && known(style, &["none", "box", "shadow", "outline"])
    {
        appearance.background_style = style.to_owned();
    }
    if let Some(opacity) = integer(get("backgroundOpacity").as_ref()) {
        appearance.background_opacity = opacity.clamp(0, 100) as i32;
    }
    if let Some(opacity) = integer(get("textOpacity").as_ref()) {
        appearance.text_opacity = opacity.clamp(1, 100) as i32;
    }
    if let Some(outline) = boolean(get("textOutline").as_ref()) {
        appearance.text_outline = outline;
    }
    if let Some(color) = hex(text(get("textOutlineColor").as_ref())) {
        appearance.text_outline_color = color;
    }
    if let Some(position) = text(get("position").as_ref())
        && known(position, &["bottom", "lower-third", "top"])
    {
        appearance.position = position.to_owned();
    }
    appearance
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn decode(value: serde_json::Value) -> Appearance {
        from_wire(value.as_object())
    }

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
        let appearance = decode(json!({
            "fontSize": {"t": "string", "v": "xxlarge"},
            "fontColor": {"t": "integer", "v": 3},
            "backgroundOpacity": {"t": "string", "v": " -5 \u{0}"},
            "textOpacity": {"t": "whole", "v": null},
            "textOutline": {"t": "string", "v": "\u{a0}TRUE\u{0}"},
            "position": {"t": "string", "v": "middle"},
            "backgroundStyle": {"t": "other"},
        }));
        assert_eq!(appearance.font_size, "xxlarge");
        assert_eq!(appearance.font_color, DEFAULT_FONT_COLOR);
        assert_eq!(appearance.background_opacity, 0);
        assert_eq!(appearance.text_opacity, 100);
        assert!(appearance.text_outline);
        assert_eq!(appearance.position, "bottom");
        assert_eq!(appearance.background_style, "box");
        assert_eq!(decode(json!(null)), Appearance::default());
    }

    #[test]
    fn numbers_clamp_like_math_clamp() {
        let appearance = decode(json!({
            "backgroundOpacity": {"t": "integer", "v": i64::MAX},
            "textOpacity": {"t": "whole", "v": 0},
        }));
        assert_eq!(appearance.background_opacity, 100);
        assert_eq!(appearance.text_opacity, 1);
    }

    #[test]
    fn long_parse_matches_dotnet() {
        assert_eq!(dotnet_parse_long("+42"), Some(42));
        assert_eq!(dotnet_parse_long("\t-9223372036854775808 "), Some(i64::MIN));
        assert_eq!(dotnet_parse_long("9223372036854775808"), None);
        assert_eq!(dotnet_parse_long("4 2"), None);
        assert_eq!(dotnet_parse_long("42\0\0"), Some(42));
        assert_eq!(dotnet_parse_long("\u{a0}42"), None);
        assert_eq!(dotnet_parse_long("-"), None);
        assert_eq!(dotnet_parse_long("1.0"), None);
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
