//! JSON parser for the toast (`bale_ui_toast_show`). Plain Rust, tested on Linux.
//!
//! `{"width", "height": the host in epx, "title", "detail": string or null, "kind": "done" | "info", "mark": ARGB,
//! "anchor": {"control": [x, y, w, h], "limit": x} or null (no top bar: the content corner)}`.

use serde_json::Value;
use ui::toast::{Anchor, Content, Kind};

pub fn parse_toast(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let number = |v: &Value| v.as_f64().map(|n| n as f32).filter(|n| n.is_finite());
    let window = (number(value.get("width")?)?, number(value.get("height")?)?);
    if !(window.0 >= 1.0 && window.1 >= 1.0) {
        return None;
    }
    let title = value.get("title")?.as_str()?.to_owned();
    if title.is_empty() {
        return None;
    }
    let detail = match value.get("detail") {
        None | Some(Value::Null) => None,
        Some(detail) => Some(detail.as_str()?.to_owned()).filter(|d| !d.is_empty()),
    };
    let kind = Kind::parse(value.get("kind")?.as_str()?)?;
    let mark = u32::try_from(value.get("mark")?.as_u64()?).ok()?;
    let anchor = match value.get("anchor") {
        None | Some(Value::Null) => Anchor::Corner,
        Some(anchor) => {
            let rect = anchor.get("control")?.as_array()?;
            if rect.len() != 4 {
                return None;
            }
            let mut control = [0.0; 4];
            for (slot, v) in control.iter_mut().zip(rect) {
                *slot = number(v)?;
            }
            if control[2] <= 0.0 || control[3] <= 0.0 {
                return None;
            }
            Anchor::Bar {
                control,
                limit: number(anchor.get("limit")?)?,
            }
        }
    };
    Some(Content {
        window,
        title,
        detail,
        kind,
        mark,
        anchor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_bar_toast() {
        let content = parse_toast(
            r#"{"width":960,"height":540,"title":"Request sent","detail":"Soon","kind":"done","mark":4294951424,
                "anchor":{"control":[881,27,28,28],"limit":590.5}}"#,
        )
        .unwrap();
        assert_eq!(content.window, (960.0, 540.0));
        assert_eq!(content.title, "Request sent");
        assert_eq!(content.detail.as_deref(), Some("Soon"));
        assert_eq!(content.kind, Kind::Done);
        assert_eq!(content.mark, 4_294_951_424);
        assert_eq!(
            content.anchor,
            Anchor::Bar {
                control: [881.0, 27.0, 28.0, 28.0],
                limit: 590.5
            }
        );
    }

    #[test]
    fn no_anchor_is_the_corner_and_an_empty_detail_is_none() {
        let content = parse_toast(
            r#"{"width":960,"height":540,"title":"Playback ended","detail":"","kind":"info","mark":1,"anchor":null}"#,
        )
        .unwrap();
        assert_eq!(content.anchor, Anchor::Corner);
        assert_eq!(content.detail, None);
    }

    #[test]
    fn refuses_what_it_cannot_draw() {
        for json in [
            r#"{"width":960,"height":540,"title":"","kind":"info","mark":1}"#,
            r#"{"width":0,"height":540,"title":"x","kind":"info","mark":1}"#,
            r#"{"width":960,"height":540,"title":"x","kind":"warn","mark":1}"#,
            r#"{"width":960,"height":540,"title":"x","kind":"info","mark":1,"anchor":{"control":[1,2,0,4],"limit":0}}"#,
            r#"{"width":960,"height":540,"title":"x","kind":"info","mark":1,"anchor":{"control":[1,2,3],"limit":0}}"#,
            "not json",
        ] {
            assert_eq!(parse_toast(json), None, "{json}");
        }
    }
}
