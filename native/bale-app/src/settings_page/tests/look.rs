//! The subtitle sample. The looks are those that the app's first version showed.

use bale_core::subtitle_appearance::Appearance;
use ui::settings::{Look, Position};

use super::super::subtitle_look::{sample, with_xbox_captions};
use crate::host::{CaptionFont, CaptionStyle};

/// A look of its own in white, without effects.
fn plain(font: &str, size: f32) -> Look {
    Look {
        font: font.to_owned(),
        size,
        color: 0xFFFF_FFFF,
        ..Look::default()
    }
}

fn appearance(size: &str, font: &str, style: &str) -> Appearance {
    Appearance {
        font_size: size.to_owned(),
        font_family: font.to_owned(),
        background_style: style.to_owned(),
        ..Appearance::default()
    }
}

const BLACK: u32 = 0xFF00_0000;

#[test]
fn a_box() {
    let expected = Look {
        fill: Some(0xBF00_0000),
        ..plain("Arial", 17.34)
    };
    assert_eq!(sample(&Appearance::default()), expected);
    let look = Appearance {
        text_outline: true,
        background_opacity: 33,
        background_color: "#7f1d1d".to_owned(),
        font_color: "#facc15".to_owned(),
        ..appearance("xlarge", "monospace", "box")
    };
    let expected = Look {
        color: 0xFFFA_CC15,
        outline: Some(BLACK),
        effect_size: 3.0 * 21.05 / 74.0,
        fill: Some(0x547F_1D1D),
        ..plain("Courier New", 21.05)
    };
    assert_eq!(sample(&look), expected);
}

#[test]
fn a_shadow_wins_over_the_outline_and_has_its_colour() {
    let look = Appearance {
        text_outline: true,
        text_outline_color: "#123456".to_owned(),
        text_opacity: 42,
        position: "top".to_owned(),
        ..appearance("small", "sans-serif", "shadow")
    };
    let expected = Look {
        color: 0x6BFF_FFFF,
        shadow: Some(0xFF12_3456),
        effect_size: 2.0 * 11.15 / 42.0,
        position: Position::Top,
        ..plain("Arial", 11.15)
    };
    assert_eq!(sample(&look), expected);
}

#[test]
fn an_outline_by_the_style_or_the_text() {
    let look = Appearance {
        background_opacity: 0,
        position: "lower-third".to_owned(),
        ..appearance("xxlarge", "serif", "outline")
    };
    let expected = Look {
        outline: Some(BLACK),
        effect_size: 3.0 * 25.39 / 92.0,
        position: Position::LowerThird,
        ..plain("Times New Roman", 25.39)
    };
    assert_eq!(sample(&look), expected);
    // A box that is fully transparent is none.
    let look = Appearance {
        background_opacity: 0,
        text_outline: true,
        ..appearance("medium", "Futura", "box")
    };
    let expected = Look {
        outline: Some(BLACK),
        effect_size: 3.0 * 13.62 / 51.0,
        ..plain("Futura", 13.62)
    };
    assert_eq!(sample(&look), expected);
}

#[test]
fn the_xboxs_captions_where_they_say_something() {
    let look = Appearance {
        text_outline: true,
        ..appearance("small", "Futura", "none")
    };
    let expected = Appearance {
        text_outline: false,
        ..appearance("large", "Futura", "box")
    };
    let unset = with_xbox_captions(&CaptionStyle::default(), &look);
    assert_eq!(unset, expected);

    let captions = CaptionStyle {
        font_color: Some("#00ff00".to_owned()),
        font_opacity: Some(50),
        font_scale: Some(1.5),
        font: Some(CaptionFont::Monospace),
        has_outline: true,
        background_color: Some("#0000ff".to_owned()),
        background_opacity: Some(0),
    };
    let expected = Look {
        color: 0x7F00_FF00,
        outline: Some(BLACK),
        effect_size: 3.0 * 21.05 / 74.0,
        ..plain("Courier New", 21.05)
    };
    let shown = with_xbox_captions(&captions, &Appearance::default());
    assert_eq!(sample(&shown), expected);
}

#[test]
fn the_xboxs_sizes_and_fonts() {
    let with = |font_scale, font| {
        let captions = CaptionStyle {
            font_scale: Some(font_scale),
            font: Some(font),
            ..CaptionStyle::default()
        };
        let look = with_xbox_captions(&captions, &Appearance::default());
        (look.font_size, look.font_family)
    };
    let pair = |size: &str, font: &str| (size.to_owned(), font.to_owned());
    assert_eq!(with(0.5, CaptionFont::Serif), pair("small", "serif"));
    assert_eq!(
        with(0.75, CaptionFont::SansSerif),
        pair("medium", "sans-serif")
    );
    assert_eq!(with(1.0, CaptionFont::Serif), pair("large", "serif"));
    assert_eq!(with(2.0, CaptionFont::Serif), pair("xxlarge", "serif"));
}
