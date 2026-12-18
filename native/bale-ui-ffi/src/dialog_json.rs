//! JSON from SkylineModalDialog and ProfilePinDialog, independent of the Windows visual tree.
use serde_json::Value;
use ui::dialog::{Button, Content, Pin, Places, Qr, Reader};

fn number(v: &Value) -> Option<f32> {
    let n = v.as_f64()? as f32;
    n.is_finite().then_some(n)
}

fn geometry<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let values: &[Value; N] = v.as_array()?.as_slice().try_into().ok()?;
    let mut result = [0.0; N];
    for (out, value) in result.iter_mut().zip(values) {
        *out = number(value)?;
    }
    Some(result)
}

pub(crate) fn parse_dialog(json: &str) -> Option<Content> {
    let value: Value = serde_json::from_str(json).ok()?;
    let buttons = value.get("buttons")?.as_array()?;
    if let Some(p) = value.get("pin") {
        if !buttons.is_empty() || value.get("qr").is_some() || value.get("reader").is_some() {
            return None;
        }
        let [size, gap, stroke] = geometry(p.get("dot")?)?;
        return Some(Content {
            pin: Some(Pin {
                name: p.get("name")?.as_str()?.to_owned(),
                status: p.get("status")?.as_str()?.to_owned(),
                error: p.get("error").map_or(Some(false), Value::as_bool)?,
                digits: p.get("digits")?.as_u64()?.min(4) as usize,
                width: number(p.get("width")?)?,
                picture: number(p.get("picture")?)?,
                unit: number(p.get("unit")?)?,
                avatar: parse_avatar(p),
                dot: (size, gap, stroke),
                key_gap: number(p.get("key_gap")?)?,
                radius: number(p.get("radius")?)?,
                key_fill: p.get("key_fill")?.as_u64()?.try_into().ok()?,
            }),
            ..Content::default()
        });
    }
    if !(1..=3).contains(&buttons.len()) {
        return None;
    }
    let buttons = buttons
        .iter()
        .map(|b| {
            Some(Button {
                label: b.get("label")?.as_str()?.to_owned(),
                destructive: b.get("destructive").map_or(Some(false), Value::as_bool)?,
                enabled: b.get("enabled").map_or(Some(true), Value::as_bool)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let qr = if let Some(q) = value.get("qr") {
        Some(Qr {
            svg: q.get("svg")?.as_str()?.to_owned(),
            address: q.get("address")?.as_str()?.to_owned(),
            frame: number(q.get("frame")?)?,
            radius: number(q.get("radius")?)?,
            pad: number(q.get("pad")?)?,
            address_width: number(q.get("address_width")?)?,
            gap: number(q.get("gap")?)?,
        })
    } else {
        None
    };
    let reader = if let Some(reader) = value.get("reader") {
        if !reader.is_object() || qr.is_some() || buttons.len() != 1 {
            return None;
        }
        let part = |name| {
            reader
                .get(name)
                .and_then(Value::as_str)
                .filter(|text| !text.trim().is_empty())
                .map(str::to_owned)
        };
        Some(Reader {
            facts: part("facts"),
            tagline: part("tagline"),
            synopsis: part("synopsis"),
        })
    } else {
        None
    };
    let p = value.get("places")?;
    Some(Content {
        qr,
        reader,
        scroll: value.get("scroll").map_or(Some(false), Value::as_bool)?,
        pin: None,
        title: value
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        message: value
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned),
        focus: value.get("focus").and_then(Value::as_u64).unwrap_or(0) as usize,
        buttons,
        places: Places {
            width: number(p.get("width")?)?,
            inner: number(p.get("inner")?)?,
            button_width: number(p.get("button_width")?)?,
            button_radius: number(p.get("button_radius")?)?,
        },
    })
}

pub(crate) fn parse_avatar(value: &Value) -> ui::profiles::AvatarPicture {
    let value = &value["avatar"];
    let string = |key| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    ui::profiles::AvatarPicture {
        tint: value["tint"]
            .as_u64()
            .and_then(|v| v.try_into().ok())
            .unwrap_or_default(),
        fill: string("fill"),
        initial: string("initial"),
        path: string("path"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_keeps_all_text_and_omits_blank_fields() {
        let content = parse_dialog(&format!(
            r#"{{"title":"Reader","buttons":[{{"label":"Close"}}],"reader":{{"facts":"2024","tagline":" ","synopsis":"First\nSecond"}},{PLACES}}}"#
        )).expect("reader");
        let reader = content.reader.expect("reader body");
        assert_eq!(reader.facts.as_deref(), Some("2024"));
        assert_eq!(reader.tagline, None);
        assert_eq!(reader.synopsis.as_deref(), Some("First\nSecond"));
    }

    // RustDialogJsonTests checks these same files against the C# writers.
    const PIN: &str = include_str!("../tests/data/pin.json");

    const PLACES: &str =
        r#""places":{"width":280,"inner":232,"button_width":110,"button_radius":7}"#;

    #[test]
    fn parses_a_dialog() {
        let json = include_str!("../tests/data/modal.json");
        let content = parse_dialog(json).expect("parses");
        assert_eq!(content.buttons.len(), 2);
        assert!(content.buttons[0].enabled);
        assert!(content.buttons[1].destructive);
        assert!(!content.buttons[1].enabled);
        assert_eq!(content.message.as_deref(), Some("Sure?"));
        assert_eq!(content.places.button_width, 110.0);
    }

    #[test]
    fn parses_a_pin_pad_and_a_qr_body() {
        let content = parse_dialog(PIN).expect("pin parses");
        let pad = content.pin.expect("pin");
        assert_eq!(pad.digits, 2);
        assert_eq!((pad.width, pad.picture, pad.unit), (200.0, 14.0, 0.5));
        let qr = include_str!("../tests/data/qr.json");
        assert_eq!(
            parse_dialog(qr).and_then(|c| c.qr).map(|q| q.frame),
            Some(160.0)
        );
    }

    #[test]
    fn a_message_scrolls_only_when_asked() {
        let plain =
            format!(r#"{{"title":"x","message":"m","buttons":[{{"label":"a"}}],{PLACES}}}"#);
        assert!(!parse_dialog(&plain).expect("plain").scroll);
        let scrolled = plain.replace(r#""message":"m","#, r#""message":"m","scroll":true,"#);
        assert!(parse_dialog(&scrolled).expect("scrolled").scroll);
        let bad = plain.replace(r#""message":"m","#, r#""message":"m","scroll":1,"#);
        assert!(parse_dialog(&bad).is_none());
    }

    #[test]
    fn buttons_need_a_string_label() {
        for button in ["null", "{}", r#"{"label":false}"#, "42"] {
            assert!(parse_dialog(&format!(r#"{{"buttons":[{button}],{PLACES}}}"#)).is_none());
        }
    }

    #[test]
    fn malformed_body_cannot_become_a_plain_dialog() {
        for body in [
            r#""pin":false"#,
            r#""qr":null"#,
            r#""qr":{"svg":"<svg/>","address":"a","radius":12,"pad":8,"address_width":320,"gap":10}"#,
        ] {
            assert!(
                parse_dialog(&format!(
                    r#"{{"buttons":[{{"label":"Done"}}],{body},{PLACES}}}"#
                ))
                .is_none()
            );
        }
    }

    #[test]
    fn pin_geometry_has_exactly_the_declared_numeric_elements() {
        for (valid, invalid) in [
            (r#""width":200"#, r#""width":null"#),
            (r#""picture":14"#, r#""picture":"x""#),
            (r#""unit":0.5,"#, ""),
            ("[10,8,1]", r#"[10,"x",8,1]"#),
            ("[10,8,1]", "[10,8,1,0]"),
        ] {
            assert!(parse_dialog(&PIN.replace(valid, invalid)).is_none());
        }
    }

    #[test]
    fn refuses_no_buttons_or_no_places() {
        assert!(parse_dialog(&format!(r#"{{"title":"x","buttons":[],{PLACES}}}"#)).is_none());
        assert!(parse_dialog(r#"{"title":"x","buttons":[{"label":"a"}]}"#).is_none());
        assert!(parse_dialog("not json").is_none());
    }
}
