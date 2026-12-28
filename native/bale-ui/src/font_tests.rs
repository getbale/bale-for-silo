//! The bundled fonts against the numbers that text is placed with.

use std::collections::BTreeMap;

use crate::test_spec::{Source, Tokens, repository_file};

/// What a font says of itself, in units of its em.
struct FontFile {
    units_per_em: f32,
    cap_height: f32,
    x_height: f32,
    /// How far a line reaches over and under the baseline, by each of the tables that say so.
    hhea: [f32; 2],
    typo: [f32; 2],
    win: [f32; 2],
}

impl FontFile {
    fn read(name: &str) -> Self {
        let data = repository_file(&format!("src/Bale.Xbox/Assets/Fonts/{name}"));
        let unsigned = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
        let signed = |at: usize| f32::from(unsigned(at) as i16);
        // The font's directory: a record of 16 bytes for each table, its name first and its place at byte 8.
        let records = data[12..].chunks(16).take(unsigned(4).into());
        let tables: BTreeMap<&[u8], usize> = records
            .map(|record| {
                let place = [record[8], record[9], record[10], record[11]];
                (&record[..4], u32::from_be_bytes(place) as usize)
            })
            .collect();
        let [head, hhea, os2] = [b"head", b"hhea", b"OS/2"].map(|name| tables[&name[..]]);
        assert!(unsigned(os2) >= 2, "older tables have no cap height");
        Self {
            units_per_em: unsigned(head + 18).into(),
            cap_height: signed(os2 + 88),
            x_height: signed(os2 + 86),
            hhea: [signed(hhea + 4), -signed(hhea + 6)],
            typo: [signed(os2 + 68), -signed(os2 + 70)],
            win: [unsigned(os2 + 74).into(), unsigned(os2 + 76).into()],
        }
    }
}

/// native/bale-core compares its own constants of Inter with the same tokens.
#[test]
fn the_specs_numbers_of_inter_are_the_bundled_fonts() {
    let font = FontFile::read("InterVariable.ttf");
    let tokens = Tokens::xbox();
    let inter = |name: &str| tokens.number(&format!("tokens/inter/{name}"));
    assert_eq!(font.units_per_em, inter("units_per_em"));
    assert_eq!(font.cap_height, inter("cap_height"));
    assert_eq!(font.x_height, inter("x_height"));
    // The three tables agree, so a label's box is the same whichever one the text engine reads.
    let line = [inter("ascent"), inter("descent")];
    assert_eq!([font.hhea, font.typo, font.win], [line; 3]);
}

#[test]
fn lines_of_inter_are_centred_with_the_fonts_ascent_and_descent() {
    let font = FontFile::read("InterVariable.ttf");
    let [ascent, descent] = font.hhea.map(f64::from);
    let em = f64::from(font.units_per_em);
    let bar = Source::new("bar_content.rs");
    assert_eq!(bar.constant("EM"), em);
    assert_eq!(bar.constant("ASCENT"), ascent);
    assert_eq!(bar.constant("DESCENT"), descent);
    for path in ["win/text.rs", "win/pieces.rs"] {
        let source = Source::new(path);
        assert_eq!(source.constant("ASCENT"), ascent / em, "{path}");
        assert_eq!(source.constant("DESCENT"), descent / em, "{path}");
    }
}

/// A badge's text is as high as its line, so its capitals are in the middle when the baseline is half of them lower.
#[test]
fn a_badges_capitals_are_centred_with_the_badge_fonts_cap_height() {
    let font = FontFile::read("PlusJakartaSans.ttf");
    // The tables agree on its line too.
    assert_eq!(font.hhea, font.typo);
    let source = Source::new("win/text.rs");
    let cap = f64::from(font.cap_height) / f64::from(font.units_per_em);
    assert_eq!(source.constant("JAKARTA_CAP"), cap);
    source.says(
        "Font::Badge(_) if self.badge.is_some() => (text.line + JAKARTA_CAP * text.size) / 2.0",
    );
    source.says("badge: Some(fonts.join(\"PlusJakartaSans.ttf\"))");
    for size in [5.0, 10.0] {
        let baseline = (size + cap * size) / 2.0;
        let middle_of_the_capitals = baseline - cap * size / 2.0;
        assert!((middle_of_the_capitals - size / 2.0).abs() < 1e-9);
    }
}
