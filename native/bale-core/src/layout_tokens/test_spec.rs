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
