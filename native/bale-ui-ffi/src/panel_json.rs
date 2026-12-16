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

fn size_field(obj: &Value, key: &str) -> Option<[f32; 2]> {
    let arr = obj.get(key)?.as_array()?;
    let size = arr.first()?.as_f64()? as f32;
    let line = arr.get(1)?.as_f64()? as f32;
    (size.is_finite() && line.is_finite() && size > 0.0 && line > 0.0).then_some([size, line])
}

fn text_field(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
}

fn bool_field(obj: &Value, key: &str, default: bool) -> bool {
    obj.get(key).and_then(Value::as_bool).unwrap_or(default)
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
            mark: text_field(item, "mark"),
            trail: text_field(item, "trail"),
            muted: bool_field(item, "muted", false),
        });
    }
    let defaults = Content::default();
    let gap_m = f32_field(&value, "gap_m", defaults.gap_m);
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
        gap_m,
        radius: f32_field(&value, "radius", defaults.radius),
        header_h: f32_field(&value, "header_h", defaults.header_h),
        header_top: f32_field(&value, "header_top", defaults.header_top),
        icon_size: f32_field(&value, "icon_size", defaults.icon_size),
        one_line_h: f32_field(&value, "one_line_h", defaults.one_line_h),
        two_line_h: f32_field(&value, "two_line_h", defaults.two_line_h),
        eyebrow: text_field(&value, "eyebrow").unwrap_or_default(),
        header_divider: bool_field(&value, "header_divider", false),
        row_radius: f32_field(&value, "row_radius", 0.0).max(0.0),
        row_gap: f32_field(&value, "row_gap", 0.0).max(0.0),
        mark_w: f32_field(&value, "mark_w", 0.0).max(0.0),
        // The menu panel's rows inset their text by the medium gap.
        row_pad: f32_field(&value, "row_pad", gap_m),
        focus_bold: bool_field(&value, "focus_bold", true),
        chrome: bool_field(&value, "chrome", false),
        row_text: size_field(&value, "row_text"),
        eyebrow_text: size_field(&value, "eyebrow_text"),
        title_text: size_field(&value, "title_text"),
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
                {"label": "Japanese", "drill_in": false, "selected": false, "enabled": true}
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
    }

    #[test]
    fn parses_library_header_rows_and_style() {
        let json = r#"{
            "title": "Filters",
            "eyebrow": "FILTER BY",
            "header_divider": true,
            "gap_m": 16,
            "row_radius": 8, "row_gap": 2, "mark_w": 15, "row_pad": 12,
            "focus_bold": false, "chrome": true,
            "row_text": [12.04, 16], "eyebrow_text": [12.04, 15.48], "title_text": [16.34, 19.78],
            "rows": [
                {"label": "Genre", "trail": "Any  ›"},
                {"label": "Reset filters", "mark": "↻", "muted": true},
                {"label": "Preserve sort & filters", "mark": "☐", "trail": " "}
            ]
        }"#;
        let c = parse_panel(json).expect("valid panel json");
        assert_eq!(c.eyebrow, "FILTER BY");
        assert!(c.header_divider && c.chrome && !c.focus_bold);
        assert_eq!(
            (c.row_radius, c.row_gap, c.mark_w, c.row_pad),
            (8.0, 2.0, 15.0, 12.0)
        );
        assert_eq!(c.row_text, Some([12.04, 16.0]));
        assert_eq!(c.title_text, Some([16.34, 19.78]));
        assert_eq!(c.rows[0].trail.as_deref(), Some("Any  ›"));
        assert!(c.rows[1].muted && c.rows[1].enabled);
        assert_eq!(c.rows[1].mark.as_deref(), Some("↻"));
        assert_eq!(c.rows[2].trail, None);
    }

    #[test]
    fn menu_rows_default_to_the_medium_gap_inset() {
        let c = parse_panel(r#"{"gap_m": 16, "rows": [{"label": "A"}]}"#).expect("valid");
        assert_eq!(c.row_pad, 16.0);
        assert!(c.focus_bold && !c.chrome && c.eyebrow.is_empty());
        assert_eq!((c.row_radius, c.row_gap, c.mark_w), (0.0, 0.0, 0.0));
        assert_eq!(c.row_text, None);
        assert!(!c.rows[0].muted && c.rows[0].mark.is_none());
    }

    #[test]
    fn rejects_missing_rows() {
        assert!(parse_panel(r#"{"title": "Empty"}"#).is_none());
    }
}
