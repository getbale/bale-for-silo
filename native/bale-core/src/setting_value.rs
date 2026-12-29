//! What the stored value of a setting says. The server hands out what a client once stored, so a switch or a number can
//! also come as text.

use serde_json::Value;

use crate::dotnet::{parse_bool, parse_long};

/// A number that isn't a whole one in its spelling (`30.0`) is read as a decimal of 96 bits, which
/// ends here.
const DECIMAL_END: f64 = (1_u128 << 96) as f64;

pub fn boolean(value: &Value) -> Option<bool> {
    match value {
        Value::String(text) => parse_bool(text),
        value => value.as_bool(),
    }
}

/// A whole number, in any spelling. A fraction is none; one beyond i64 counts as i64's end.
pub fn integer(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => parse_long(text),
        value => value.as_i64().or_else(|| {
            let number = value.as_f64()?;
            (number.fract() == 0.0 && number.abs() <= DECIMAL_END).then_some(number as i64)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_switch_is_a_boolean_or_its_word() {
        for (value, expected) in [
            (json!(true), Some(true)),
            (json!(false), Some(false)),
            (json!(" FALSE "), Some(false)),
            (json!("yes"), None),
            (json!(1), None),
            (json!(null), None),
            (json!({}), None),
        ] {
            assert_eq!(boolean(&value), expected, "{value}");
        }
    }

    #[test]
    fn a_number_is_whole_in_any_spelling() {
        for (json, expected) in [
            ("10", Some(10)),
            ("10.0", Some(10)),
            ("1.2e1", Some(12)),
            ("\" 45 \"", Some(45)),
            ("-5", Some(-5)),
            ("9223372036854775807", Some(i64::MAX)),
            ("9223372036854775808", Some(i64::MAX)),
            ("1e28", Some(i64::MAX)),
            ("-1e28", Some(i64::MIN)),
            ("1e29", None),
            ("12.5", None),
            ("\"45.0\"", None),
            ("\"1e2\"", None),
            ("true", None),
            ("null", None),
            ("[1]", None),
        ] {
            let value: Value = serde_json::from_str(json).unwrap();
            assert_eq!(integer(&value), expected, "{json}");
        }
    }
}
