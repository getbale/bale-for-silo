//! QR codes for a phone: the page where a sign-in is approved, and the links of Settings › Server › About.

use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};
use ui::qr;

/// As many light squares as the standard asks for around a code.
const EDGE: usize = 4;

/// The code of this text. None: it is too long for one.
pub fn qr_code(text: &str) -> Option<qr::QrCode> {
    let segments = [segment(text)];
    // The correction stays the medium one: a better one that happens to fit makes the code no easier to read from a TV.
    let code = QrCode::encode_segments_advanced(
        &segments,
        QrCodeEcc::Medium,
        Version::MIN,
        Version::MAX,
        None,
        false,
    )
    .ok()?;
    let is_dark = |x, y| code.get_module(x as i32, y as i32);
    Some(qr::QrCode::new(code.size() as usize, EDGE, is_dark))
}

/// The text in the shortest form a code has for it.
fn segment(text: &str) -> QrSegment {
    if QrSegment::is_numeric(text) {
        return QrSegment::make_numeric(text);
    }
    if QrSegment::is_alphanumeric(text) {
        return QrSegment::make_alphanumeric(text);
    }
    // Every reader takes bytes for Latin letters where they can be some, and for UTF-8 else.
    let latin: Result<Vec<u8>, _> = text.chars().map(u8::try_from).collect();
    match latin {
        Ok(latin) => QrSegment::make_bytes(&latin),
        Err(_) => QrSegment::make_bytes(text.as_bytes()),
    }
}

#[cfg(test)]
mod tests {
    use qrcodegen::Mask;
    use serde::Deserialize;

    use super::*;

    /// What QRCoder made of them, which drew Bale's codes before.
    #[derive(Deserialize)]
    struct Recorded {
        codes: Vec<Code>,
        sizes: Vec<Size>,
    }

    #[derive(Deserialize)]
    struct Code {
        text: String,
        /// Without the edge; `#`: dark.
        rows: Vec<String>,
    }

    #[derive(Deserialize)]
    struct Size {
        of: String,
        length: usize,
        /// With the edge; None: it is too long.
        size: Option<usize>,
    }

    fn recorded() -> Recorded {
        serde_json::from_str(include_str!("../tests/data/qr-codes.json")).unwrap()
    }

    /// The mask that a code says it has, in the format's bits beside its upper left corner.
    fn mask_of(rows: &[String]) -> Mask {
        let is_dark = |x: usize| u8::from(rows[8].as_bytes()[x] == b'#');
        Mask::new((is_dark(2) << 2 | is_dark(3) << 1 | is_dark(4)) ^ 0b101)
    }

    #[test]
    fn with_the_same_mask_every_square_is_the_same() {
        for Code { text, rows } in recorded().codes {
            let code = QrCode::encode_segments_advanced(
                &[segment(&text)],
                QrCodeEcc::Medium,
                Version::MIN,
                Version::MAX,
                Some(mask_of(&rows)),
                false,
            )
            .unwrap();
            let row = |y| {
                let square = |x| if code.get_module(x, y) { '#' } else { '.' };
                (0..code.size()).map(square).collect::<String>()
            };
            assert_eq!(
                (0..code.size()).map(row).collect::<Vec<_>>(),
                rows,
                "{text}"
            );
        }
    }

    #[test]
    fn a_code_is_as_large_as_it_always_was() {
        for Size { of, length, size } in recorded().sizes {
            let code = qr_code(&of.repeat(length));
            assert_eq!(code.map(|code| code.side()), size, "{length} of {of}");
        }
    }

    #[test]
    fn a_light_edge_is_around_it() {
        let code = qr_code("https://example.org/privacy").unwrap();
        let is_light = |squares: &[bool]| squares.iter().all(|is_dark| !is_dark);
        let rows: Vec<_> = code.rows().collect();
        let side = code.side();
        assert_eq!(rows.len(), side);
        for (at, row) in rows.into_iter().enumerate() {
            if (EDGE..side - EDGE).contains(&at) {
                assert!(is_light(&row[..EDGE]) && is_light(&row[side - EDGE..]));
                assert!(row[EDGE..].iter().any(|is_dark| *is_dark));
            } else {
                assert!(is_light(row));
            }
        }
    }
}
