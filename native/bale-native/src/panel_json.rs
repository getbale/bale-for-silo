//! JSON parser for the menu panel's content (`bale_ui_panel_set`). Plain Rust, tested on Linux.

use serde_json::Value;
use ui::panel::{Content, Row};

fn f32_field(obj: &Value, key: &str, default: f32) -> f32 {
    obj.get(key)
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn rect_field(obj: &Value, key: &str) -> [f32; 4] {
    let Some(arr) = obj.get(key).and_then(Value::as_array) else {
        return [0.0; 4];
    };
    if arr.len() < 4 {
        return [0.0; 4];
    }
    let mut out = [0.0; 4];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = arr[i]
            .as_f64()
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
    }
    out
}

pub fn parse_panel(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let rows_val = value.get("rows")?.as_array()?;
    let mut rows = Vec::with_capacity(rows_val.len());
    for item in rows_val {
        let label = item
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let details = item
            .get("value")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string);
        rows.push(Row {
            label,
            value: details,
            drill_in: item
                .get("drill_in")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            selected: item
                .get("selected")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            enabled: item.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            muted: item.get("muted").and_then(Value::as_bool).unwrap_or(false),
            heading: item
                .get("heading")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            destructive: item
                .get("destructive")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        });
    }
    let defaults = Content::default();
    Some(Content {
        title: value
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        drill_in: value
            .get("drill_in")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        rows,
        focus: value.get("focus").and_then(Value::as_u64).unwrap_or(0) as usize,
        divider_before: value
            .get("divider_before")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        accent: value
            .get("accent")
            .and_then(Value::as_u64)
            .map(|v| v as u32)
            .unwrap_or(defaults.accent),
        scrim: f32_field(&value, "scrim", defaults.scrim),
        panel: rect_field(&value, "panel"),
        rows_height: f32_field(&value, "rows_height", 0.0),
        capped: value
            .get("capped")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        show_header: value
            .get("show_header")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        pad: f32_field(&value, "pad", defaults.pad),
        gap_s: f32_field(&value, "gap_s", defaults.gap_s),
        gap_m: f32_field(&value, "gap_m", defaults.gap_m),
        radius: f32_field(&value, "radius", defaults.radius),
        header_h: f32_field(&value, "header_h", defaults.header_h),
        header_top: f32_field(&value, "header_top", defaults.header_top),
        icon_size: f32_field(&value, "icon_size", defaults.icon_size),
        one_line_h: f32_field(&value, "one_line_h", defaults.one_line_h),
        two_line_h: f32_field(&value, "two_line_h", defaults.two_line_h),
        group_h: f32_field(&value, "group_h", defaults.group_h),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_panel_rows_and_placement() {
        let json = r#"{
            "title": "Audio",
            "drill_in": true,
            "focus": 1,
            "divider_before": 0,
            "accent": 4283403519,
            "scrim": 0.4,
            "panel": [656, 120, 256, 200],
            "rows_height": 144,
            "capped": true,
            "show_header": true,
            "rows": [
                {"label": "Auto", "value": "English · 5.1", "selected": true, "enabled": true},
                {"label": "Japanese", "drill_in": false, "selected": false, "enabled": true, "muted": true}
            ]
        }"#;
        let content = parse_panel(json).expect("valid panel json");
        assert_eq!(content.title, "Audio");
        assert!(content.drill_in);
        assert_eq!(content.focus, 1);
        assert_eq!(content.panel, [656.0, 120.0, 256.0, 200.0]);
        assert_eq!(content.rows.len(), 2);
        assert!(content.rows[0].selected);
        assert_eq!(content.rows[0].value.as_deref(), Some("English · 5.1"));
        assert_eq!(content.rows[1].value, None);
        assert!(content.rows[1].muted && !content.rows[0].muted);
    }

    #[test]
    fn rejects_missing_rows() {
        assert!(parse_panel(r#"{"title": "Empty"}"#).is_none());
    }
}
