//! VP9: our own uncompressed-header reader for a keyframe (VP9 spec 6.2) plus the MP4 vpcC record (VP codec
//! ISO-BMFF binding) for level, primaries and transfer. VP9 has no chroma siting syntax.

use super::nal::Bits;
use super::{CHROMA_LOC_UNSPECIFIED, FIELD_PROGRESSIVE, Fail, Parsed, Stream};

/// A vpcC record (version 1, flags 0) as opposed to Matroska's CodecPrivate feature list (ID, length 1, value).
fn is_vpcc(d: &[u8]) -> bool {
    d.len() >= 12 && d[0] == 1 && d[1..4] == [0, 0, 0]
}

pub fn parse(extradata: &[u8], frame: &[u8]) -> Parsed {
    let mut b = Bits::new(frame);
    let e = || Fail::Data;
    if b.bits(2).ok_or_else(e)? != 2 {
        return Err(Fail::Data); // frame_marker
    }
    let lo = b.bit().ok_or_else(e)?;
    let hi = b.bit().ok_or_else(e)?;
    let profile = (hi << 1) | lo;
    if profile == 3 {
        b.bit().ok_or_else(e)?; // reserved_zero
    }
    if b.flag().ok_or_else(e)? {
        return Err(Fail::Data); // show_existing_frame: not a keyframe
    }
    let frame_type = b.bit().ok_or_else(e)?;
    b.skip(2).ok_or_else(e)?; // show_frame, error_resilient_mode
    if frame_type != 0 {
        return Err(Fail::Data); // not a key frame
    }
    if b.bits(24).ok_or_else(e)? != 0x49_8342 {
        return Err(Fail::Data); // frame_sync_code
    }
    let mut s = Stream {
        profile: Some(profile as i32),
        ..Stream::default()
    };
    s.bit_depth = if profile >= 2 {
        if b.flag().ok_or_else(e)? { 12 } else { 10 }
    } else {
        8
    };
    let cs = b.bits(3).ok_or_else(e)?;
    let (sx, sy);
    if cs != 7 {
        s.colour.full_range = Some(b.flag().ok_or_else(e)?);
        if profile == 1 || profile == 3 {
            sx = b.bit().ok_or_else(e)?;
            sy = b.bit().ok_or_else(e)?;
            b.bit().ok_or_else(e)?; // reserved_zero
        } else {
            (sx, sy) = (1, 1);
        }
    } else {
        // CS_RGB: full range 4:4:4.
        s.colour.full_range = Some(true);
        (sx, sy) = (0, 0);
        if profile == 1 || profile == 3 {
            b.bit().ok_or_else(e)?;
        }
    }
    s.chroma_format = match (sx, sy) {
        (1, 1) => Some(1),
        (1, 0) => Some(2),
        (0, 0) => Some(3),
        _ => None,
    };
    // color_space -> H.273 matrix: 1 BT.601, 2 BT.709, 3 SMPTE-170, 4 SMPTE-240, 5 BT.2020, 7 RGB.
    s.colour.matrix = Some(match cs {
        1 => 5,
        2 => 1,
        3 => 6,
        4 => 7,
        5 => 9,
        7 => 0,
        _ => 2,
    });
    s.width = b.bits(16).ok_or_else(e)? + 1;
    s.height = b.bits(16).ok_or_else(e)? + 1;
    (s.coded_width, s.coded_height) = (s.width, s.height);
    s.field_order = Some(FIELD_PROGRESSIVE);
    s.colour.chroma_location = Some(CHROMA_LOC_UNSPECIFIED);
    s.dpb = Some(9); // 8 reference slots + the current frame (the wrapper's rule)
    s.reorder = Some(0);
    if is_vpcc(extradata) {
        s.level = Some(i32::from(extradata[5]));
        s.colour.primaries = Some(extradata[7]);
        s.colour.transfer = Some(extradata[8]);
    }
    Ok(s)
}
