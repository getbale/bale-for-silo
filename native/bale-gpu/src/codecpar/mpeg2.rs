//! MPEG-2 video: our own reader for the sequence header, sequence extension, sequence display extension and the
//! first picture coding extension (ISO/IEC 13818-2 6.2.2-6.2.3), from the extradata and the first keyframe.

use super::nal::{self, Bits};
use super::{CHROMA_LOC_LEFT, FIELD_BB, FIELD_PROGRESSIVE, FIELD_TT, Fail, Parsed, Stream, ratio};

/// frame_rate_code 1..8.
const FRAME_RATES: [(u64, u64); 9] = [
    (0, 1),
    (24000, 1001),
    (24, 1),
    (25, 1),
    (30000, 1001),
    (30, 1),
    (50, 1),
    (60000, 1001),
    (60, 1),
];

pub fn parse(extradata: &[u8], frame: &[u8]) -> Parsed {
    let mut s = Stream::default();
    let mut aspect = 1;
    let mut rate_code = 0usize;
    let mut rate_ext = (0u64, 0u64);
    let mut progressive = None;
    let mut seen_sequence = false;
    for unit in nal::annexb(extradata).into_iter().chain(nal::annexb(frame)) {
        let mut b = Bits::at(unit, 8);
        match unit.first() {
            Some(0xB3) => {
                seen_sequence = true;
                s.width = b.bits(12).unwrap_or(0);
                s.height = b.bits(12).unwrap_or(0);
                aspect = b.bits(4).unwrap_or(1);
                rate_code = b.bits(4).unwrap_or(0) as usize;
            }
            Some(0xB5) => match b.bits(4) {
                Some(1) => {
                    // Sequence extension.
                    let Some(pl) = b.bits(8) else { continue };
                    s.profile = Some(((pl >> 4) & 7) as i32);
                    s.level = Some((pl & 15) as i32);
                    let p = b.bit().unwrap_or(1);
                    progressive = Some(p == 1);
                    s.chroma_format = Some(match b.bits(2).unwrap_or(1) {
                        2 => 2,
                        3 => 3,
                        _ => 1,
                    });
                    let wext = b.bits(2).unwrap_or(0);
                    let hext = b.bits(2).unwrap_or(0);
                    s.width |= wext << 12;
                    s.height |= hext << 12;
                    b.skip(12 + 1 + 8); // bit_rate_extension, marker, vbv_buffer_size_extension
                    // Trailing zero bytes are trimmed by the start-code splitter, so a missing bit is 0.
                    s.reorder = Some(1 - b.bit().unwrap_or(0) as u8);
                    rate_ext = (
                        u64::from(b.bits(2).unwrap_or(0)),
                        u64::from(b.bits(5).unwrap_or(0)),
                    );
                }
                Some(2) => {
                    // Sequence display extension: video_format, colour_description.
                    b.skip(3);
                    if b.flag() == Some(true) {
                        s.colour.primaries = b.bits(8).map(|v| v as u8);
                        s.colour.transfer = b.bits(8).map(|v| v as u8);
                        s.colour.matrix = b.bits(8).map(|v| v as u8);
                    }
                }
                Some(8) if progressive == Some(false) && s.field_order.is_none() => {
                    // Picture coding extension: f_codes, intra_dc_precision, picture_structure, top_field_first.
                    b.skip(16 + 2);
                    let structure = b.bits(2).unwrap_or(3);
                    let tff = b.bit().unwrap_or(0);
                    s.field_order = Some(match (structure, tff) {
                        (3, 1) | (1, _) => FIELD_TT,
                        _ => FIELD_BB,
                    });
                }
                _ => {}
            },
            _ => {}
        }
    }
    if !seen_sequence || s.width == 0 || s.height == 0 {
        return Err(Fail::Data);
    }
    if progressive == Some(true) {
        s.field_order = Some(FIELD_PROGRESSIVE);
    }
    s.interlaced = progressive == Some(false);
    if let Some(&(n, d)) = FRAME_RATES.get(rate_code).filter(|_| rate_code > 0) {
        s.frame_rate = ratio(n * (rate_ext.0 + 1), d * (rate_ext.1 + 1));
    }
    s.bit_depth = 8;
    s.chroma_format.get_or_insert(1);
    s.colour.full_range = Some(false);
    s.colour.chroma_location = Some(CHROMA_LOC_LEFT);
    (s.coded_width, s.coded_height) = (s.width, s.height);
    // aspect_ratio_information is the display aspect ratio: SAR = DAR * height / width.
    let (w, h) = (u64::from(s.width), u64::from(s.height));
    s.sar = match aspect {
        1 => Some((1, 1)),
        2 => ratio(4 * h, 3 * w),
        3 => ratio(16 * h, 9 * w),
        4 => ratio(221 * h, 100 * w),
        _ => None,
    };
    Ok(s)
}
