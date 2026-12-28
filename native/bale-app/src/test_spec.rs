//! The UI spec (docs/ui) for the tests of what the pages hand to their drawing.

use std::path::Path;

use serde_json::Value;

/// A file of the spec by its path under docs/ui, its white space as single blanks.
pub fn spec_file(path: &str) -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ui");
    let text = std::fs::read_to_string(folder.join(path)).unwrap_or_else(|error| {
        panic!("{error}: the UI spec is a submodule (git submodule update --init)")
    });
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The Xbox's tokens as the spec's generator resolved them.
pub struct Tokens(Value);

impl Tokens {
    pub fn xbox() -> Self {
        let text = spec_file("tokens/ui-tokens.xbox.json");
        Self(serde_json::from_str(&text).unwrap())
    }

    /// `path` is a JSON pointer.
    pub fn number(&self, path: &str) -> f32 {
        let value = self.0.pointer(path).and_then(Value::as_f64);
        value.unwrap_or_else(|| panic!("the spec has no number {path}")) as f32
    }

    /// `#RRGGBB` as an opaque ARGB value.
    pub fn argb(&self, path: &str) -> u32 {
        let hex = self.0.pointer(path).and_then(Value::as_str);
        let hex = hex.and_then(|colour| colour.strip_prefix('#')).unwrap();
        0xFF00_0000 | u32::from_str_radix(hex, 16).unwrap()
    }
}

/// The number between two parts of a text of the spec.
pub fn number_between(text: &str, before: &str, after: &str) -> f32 {
    let numbers = text.split(before).skip(1);
    let mut numbers = numbers.filter_map(|rest| rest.split_once(after)?.0.parse().ok());
    let number = numbers.next();
    number.unwrap_or_else(|| panic!("the spec no longer says {before:?} … {after:?}"))
}
