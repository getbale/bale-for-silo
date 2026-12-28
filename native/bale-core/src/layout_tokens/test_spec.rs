//! The UI spec (docs/ui) as the tests read it: the values its generator resolved for each platform, and the text of its
//! pages and render scripts. Nothing here holds a value of its own, so a changed token fails the test that uses it.

use std::path::PathBuf;

use serde_json::Value;

use super::{LayoutPlatform, LayoutTokensTable, compute};

/// The spec's platforms. Bale runs on the first; the others show that the rules don't lean on its numbers.
/// Android TV gives the layout the same canvas as the Xbox.
pub(crate) const PLATFORMS: [(&str, LayoutPlatform); 4] = [
    ("xbox", LayoutPlatform::XBOX),
    ("androidtv", LayoutPlatform::XBOX),
    ("tvos", full_hd(80.0, 60.0, 1.0)),
    ("roku", full_hd(96.0, 54.0, 3.0)),
];

const fn full_hd(safe_side: f64, safe_top: f64, step: f64) -> LayoutPlatform {
    LayoutPlatform {
        width: 1920.0,
        height: 1080.0,
        safe_side,
        safe_top,
        step,
    }
}

pub(crate) fn tokens_of(platform: &str) -> LayoutTokensTable {
    let (_, platform) = PLATFORMS
        .iter()
        .find(|(name, _)| *name == platform)
        .unwrap();
    compute(*platform).unwrap()
}

/// The spec as its generator resolved it for a platform.
pub(crate) fn spec(platform: &str) -> Value {
    let text = spec_file(&format!("tokens/ui-tokens.{platform}.json"));
    serde_json::from_str(&text).unwrap()
}

/// A file of the spec by its path under docs/ui.
pub(crate) fn spec_file(path: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/ui")
        .join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("{error}: the UI spec is a submodule (git submodule update --init)")
    })
}

pub(crate) fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

pub(crate) fn numbers(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(number).collect()
}

/// A colour of the spec, `#RRGGBB`, as an opaque ARGB value.
pub(crate) fn argb(value: &Value) -> u32 {
    let hex = value.as_str().and_then(|text| text.strip_prefix('#'));
    let rgb = hex.filter(|hex| hex.len() == 6);
    let rgb = rgb.and_then(|hex| u32::from_str_radix(hex, 16).ok());
    0xFF00_0000 | rgb.unwrap_or_else(|| panic!("no colour: {value}"))
}

/// The number that follows `marker` in a text of the spec. Where the marker stands more than once, each place has to say
/// the same number.
pub(crate) fn number_after(text: &str, marker: &str) -> f64 {
    let number = |(start, _): (usize, &str)| {
        let digits = text[start + marker.len()..]
            .chars()
            .take_while(|&letter| letter.is_ascii_digit() || letter == '.')
            .collect::<String>();
        digits.parse::<f64>().ok()
    };
    let found: Vec<f64> = text.match_indices(marker).filter_map(number).collect();
    let [first, others @ ..] = &found[..] else {
        panic!("the spec no longer has a number after {marker:?}");
    };
    assert!(
        others.iter().all(|other| other == first),
        "{marker:?}: {found:?}"
    );
    *first
}
