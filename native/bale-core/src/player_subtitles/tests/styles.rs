//! The settings' look in ASS's terms.

use super::super::layer::{Look, Style};
use crate::subtitle_appearance::Appearance;

fn with(change: impl FnOnce(&mut Appearance)) -> Look {
    let mut look = Appearance::default();
    change(&mut look);
    Style::of(&look).look
}

fn yellow(background: &str, has_outline: bool, change: impl FnOnce(&mut Appearance)) -> Look {
    with(|look| {
        look.font_color = "#facc15".to_owned();
        look.text_opacity = 50;
        look.text_outline_color = "#1e3a5f".to_owned();
        look.background_style = background.to_owned();
        look.text_outline = has_outline;
        change(look);
    })
}

#[test]
fn the_default_is_white_on_a_black_box_that_a_quarter_shows_through() {
    let expected = Look {
        font_size: 60,
        primary_colour: 0x00FF_FFFF,
        outline_colour: 0,
        // 75 per cent is an alpha of 191.
        back_colour: 0x4000_0000,
        border_style: 4,
        outline: 0.0,
        shadow: 7.5,
        alignment: 2,
        margin_v: 54,
    };
    let style = Style::of(&Appearance::default());
    assert_eq!((style.look, style.font.as_str()), (expected, "Arial"));
}

#[test]
fn a_background_is_drawn_as_on_android() {
    let boxed = yellow("box", true, |look| {
        look.background_color = "#7f1d1d".to_owned();
        look.background_opacity = 100;
    });
    assert_eq!((boxed.border_style, boxed.outline), (4, 3.0));
    assert_eq!(boxed.back_colour, 0x001D_1D7F);
    assert_eq!(boxed.outline_colour, 0x005F_3A1E);
    // 50 per cent is an alpha of 127.
    assert_eq!(boxed.primary_colour, 0x8015_CCFA);

    let drawn = |look: Look| (look.border_style, look.outline, look.shadow);
    let shadow = yellow("shadow", true, |_| {});
    assert_eq!(drawn(shadow), (1, 0.0, 2.0));
    assert_eq!(shadow.back_colour, 0x005F_3A1E);
    assert_eq!(drawn(yellow("outline", false, |_| {})), (1, 3.0, 0.0));
    assert_eq!(drawn(yellow("none", false, |_| {})), (1, 0.0, 0.0));
    assert_eq!(drawn(yellow("none", true, |_| {})), (1, 3.0, 0.0));
    let unseen = yellow("box", false, |look| look.background_opacity = 0);
    assert_eq!(drawn(unseen), (1, 0.0, 0.0));
    assert_eq!(unseen.back_colour, 0xFF00_0000);
}

#[test]
fn sizes_fonts_and_places_are_the_scripts() {
    let sizes = ["small", "medium", "large", "xlarge", "xxlarge"].map(|size| {
        let look = with(|look| look.font_size = size.to_owned());
        assert_eq!(look.shadow, look.font_size as f32 / 8.0);
        look.font_size
    });
    assert_eq!(sizes, [42, 51, 60, 74, 92]);
    let fonts = ["sans-serif", "serif", "monospace", "Helvetica Neue"].map(|family| {
        let look = Appearance {
            font_family: family.to_owned(),
            ..Appearance::default()
        };
        Style::of(&look).font
    });
    let known = ["Arial", "Times New Roman", "Courier New", "Helvetica Neue"];
    assert_eq!(fonts, known);
    let place = |position: &str| {
        let look = with(|look| look.position = position.to_owned());
        (look.alignment, look.margin_v)
    };
    assert_eq!(place("bottom"), (2, 54));
    assert_eq!(place("top"), (8, 54));
    assert_eq!(place("lower-third"), (2, 194));
}

#[test]
fn a_look_that_cant_be_is_made_good_first() {
    let look = with(|look| {
        look.font_color = "white".to_owned();
        look.text_opacity = 0;
    });
    // White, and never less than one per cent of it.
    assert_eq!(look.primary_colour, 0xFDFF_FFFF);
}
