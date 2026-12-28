//! What an accent is measured against, compared with the UI spec's resolved colours.

use super::*;
use crate::layout_tokens::test_spec::{argb, number, spec};

#[test]
fn an_accent_is_measured_against_the_specs_surfaces() {
    let spec = spec("xbox");
    let colors = &spec["colors"];
    assert_eq!(PAGE_BACKGROUND, argb(&colors["page_background"]));
    assert_eq!(TEXT_PRIMARY, argb(&colors["text"]["primary"]));
    assert_eq!(DIALOG_SURFACE, argb(&colors["surface"]["dialog"]));
    assert_eq!(PANEL_SURFACE, argb(&colors["surface"]["panel"]));
}

#[test]
fn an_accent_is_lightened_and_clamped_by_the_specs_rules() {
    let accent = &spec("xbox")["accent"];
    assert_eq!(ACCENT_DEFAULT, argb(&accent["default"]));
    assert_eq!(ACCENT_TINT_OPACITY, number(&accent["tint_alpha"]));
    assert_eq!(f64::from(ACCENT_STEPS), number(&accent["mix_steps"]));
    assert_eq!(TEXT_PRIMARY, argb(&accent["lighten_toward"]));
    let backdrop = &accent["backdrop"];
    let clamps = ["max_saturation", "min_value", "max_value"].map(|key| number(&backdrop[key]));
    let expected = [
        BACKDROP_MAX_SATURATION,
        BACKDROP_MIN_VALUE,
        BACKDROP_MAX_VALUE,
    ];
    assert_eq!(expected, clamps);
    assert_eq!(BACKDROP_CONTRAST, number(&accent["contrast"]["backdrop"]));
}

#[test]
fn the_inks_on_an_accent_are_the_specs() {
    let ink = &spec("xbox")["accent"]["ink"];
    assert_eq!(accent_ink_on(0xFF00_0000), argb(&ink["light"]));
    assert_eq!(accent_ink_on(0xFFFF_FFFF), argb(&ink["dark"]));
    // A grey on which neither can be read well.
    assert_eq!(accent_ink_on(0xFF79_7979), argb(&ink["fallback"]));
}
