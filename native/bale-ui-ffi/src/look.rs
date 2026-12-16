use serde_json::Value;
use ui::settings::{Look, Position};

/// A caption sample's look: `{"font", "size" (epx), "color" (ARGB), "outline", "shadow", "fill" (ARGB or null),
/// "position": "bottom" | "lower_third" | "top"}`.
pub(crate) fn parse_look(value: &Value) -> Option<Look> {
    let argb = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
    };
    Some(Look {
        font: value.get("font")?.as_str()?.to_owned(),
        size: value.get("size")?.as_f64()? as f32,
        color: argb("color")?,
        outline: argb("outline"),
        shadow: argb("shadow"),
        effect_size: value
            .get("effect_size")
            .and_then(Value::as_f64)
            .unwrap_or(1.0) as f32,
        fill: argb("fill"),
        position: match value.get("position").and_then(Value::as_str) {
            Some("top") => Position::Top,
            Some("lower_third") => Position::LowerThird,
            _ => Position::Bottom,
        },
    })
}

#[test]
fn parses_drop_shadow_without_outline() {
    let look = parse_look(&serde_json::json!({
        "font":"Arial", "size":17.34, "color":4294967295u32, "shadow":0xff123456u32,
        "outline":null, "fill":null, "effect_size":0.578, "position":"bottom"
    }))
    .unwrap();
    assert_eq!(look.shadow, Some(0xff123456));
    assert_eq!(look.effect_size, 0.578);
    assert_eq!(look.outline, None);
}
