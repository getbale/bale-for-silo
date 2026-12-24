//! The settings that hold a spoken or written language.

use serde_json::Value;

use super::{Fields, row};
use crate::dotnet::is_blank;

/// A language tag, not what clients stored for none (LanguageOptions.isPreservableTag). `x-silo-original`, which stands
/// for a title's original language as no value does, is none either.
pub fn language(value: &Value) -> Option<String> {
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

/// The languages seen in the library, which the server names with the setting.
pub fn suggestions(rows: &[Fields], key: &str) -> Vec<String> {
    let values: Option<Vec<Value>> = row(rows, key).and_then(|row| row.get("suggested_values"));
    let values = values.iter().flatten().filter_map(Value::as_str);
    let named = values.filter(|text| !is_blank(Some(text)));
    named.map(str::to_owned).collect()
}
