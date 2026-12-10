//! AV1: our own sequence header OBU parser (AV1 spec 5.5) and the HDR metadata OBUs (5.8.3/5.8.4), from the av1C
//! configOBUs or the first temporal unit. Own code rather than a crate: the sequence header is ~100 lines of
//! straight syntax, and it keeps a reduced still-picture header (E_UNSUPPORTED) and every bound under our control.

use super::nal::{Bits, leb128};
use super::{
    CHROMA_LOC_LEFT, CHROMA_LOC_TOPLEFT, CHROMA_LOC_UNSPECIFIED, FIELD_PROGRESSIVE, Fail,
    Mastering, Parsed, Stream, ratio,
};

const OBU_SEQUENCE_HEADER: u8 = 1;
const OBU_METADATA: u8 = 5;
/// OBUs looked at per buffer.
const MAX_OBUS: usize = 4096;

/// The OBUs of a buffer: (type, payload). Stops at a malformed header or a size past the end.
fn obus(buf: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < buf.len() && out.len() < MAX_OBUS {
        let h = buf[p];
        if h & 0x80 != 0 {
            break; // forbidden bit
        }
        let kind = (h >> 3) & 0x0F;
        let extension = h & 0x04 != 0;
        let has_size = h & 0x02 != 0;
        p += 1 + usize::from(extension);
        if p > buf.len() {
            break;
        }
        let size = if has_size {
            let Some(size) = leb128(buf, &mut p) else {
                break;
            };
            let Ok(size) = usize::try_from(size) else {
                break;
            };
            size
        } else {
            buf.len() - p
        };
        if size > buf.len() - p {
            break;
        }
        out.push((kind, &buf[p..p + size]));
        p += size;
    }
    out
}

/// Sequence header OBU payload -> stream fields (AV1 spec 5.5.1-5.5.2).
fn sequence_header(d: &[u8]) -> Parsed {
    let mut b = Bits::new(d);
    let e = || Fail::Data;
    let profile = b.bits(3).ok_or_else(e)?;
    b.bit().ok_or_else(e)?; // still_picture
    if b.flag().ok_or_else(e)? {
        return Err(Fail::Unsupported); // reduced_still_picture_header
    }
    let mut s = Stream {
        profile: Some(profile as i32),
        ..Stream::default()
    };
    let mut timing = None;
    let mut decoder_model = false;
    let mut buffer_delay_bits = 0;
    if b.flag().ok_or_else(e)? {
        // timing_info()
        let num_units = b.bits(32).ok_or_else(e)?;
        let time_scale = b.bits(32).ok_or_else(e)?;
        let equal = b.flag().ok_or_else(e)?;
        let ticks = if equal {
            Some(b.uvlc().ok_or_else(e)?)
        } else {
            None
        };
        timing = ticks.map(|t| (time_scale, num_units, t));
        decoder_model = b.flag().ok_or_else(e)?;
        if decoder_model {
            buffer_delay_bits = b.bits(5).ok_or_else(e)? + 1;
            b.skip(32 + 5 + 5).ok_or_else(e)?;
        }
    }
    let initial_display_delay = b.flag().ok_or_else(e)?;
    let ops = b.bits(5).ok_or_else(e)? + 1;
    for i in 0..ops {
        b.skip(12).ok_or_else(e)?; // operating_point_idc
        let level = b.bits(5).ok_or_else(e)?;
        if i == 0 {
            s.level = Some(level as i32);
        }
        if level > 7 {
            b.bit().ok_or_else(e)?; // seq_tier
        }
        if decoder_model && b.flag().ok_or_else(e)? {
            b.skip(2 * buffer_delay_bits as usize + 1).ok_or_else(e)?;
        }
        if initial_display_delay && b.flag().ok_or_else(e)? {
            b.skip(4).ok_or_else(e)?;
        }
    }
    let wbits = b.bits(4).ok_or_else(e)? + 1;
    let hbits = b.bits(4).ok_or_else(e)? + 1;
    s.width = b.bits(wbits).ok_or_else(e)?.checked_add(1).ok_or_else(e)?;
    s.height = b.bits(hbits).ok_or_else(e)?.checked_add(1).ok_or_else(e)?;
    (s.coded_width, s.coded_height) = (s.width, s.height);
    if b.flag().ok_or_else(e)? {
        b.skip(4 + 3).ok_or_else(e)?; // frame id lengths
    }
    b.skip(3).ok_or_else(e)?; // use_128x128_superblock, enable_filter_intra, enable_intra_edge_filter
    b.skip(4).ok_or_else(e)?; // interintra, masked compound, warped motion, dual filter
    let order_hint = b.flag().ok_or_else(e)?;
    if order_hint {
        b.skip(2).ok_or_else(e)?; // enable_jnt_comp, enable_ref_frame_mvs
    }
    let force_screen_content = if b.flag().ok_or_else(e)? {
        2
    } else {
        b.bits(1).ok_or_else(e)?
    };
    if force_screen_content > 0 && !b.flag().ok_or_else(e)? {
        b.skip(1).ok_or_else(e)?; // seq_force_integer_mv
    }
    if order_hint {
        b.skip(3).ok_or_else(e)?;
    }
    b.skip(3).ok_or_else(e)?; // enable_superres, enable_cdef, enable_restoration
    // color_config()
    let high = b.flag().ok_or_else(e)?;
    s.bit_depth = if profile == 2 && high {
        if b.flag().ok_or_else(e)? { 12 } else { 10 }
    } else if high {
        10
    } else {
        8
    };
    let mono = profile != 1 && b.flag().ok_or_else(e)?;
    let (cp, tc, mc) = if b.flag().ok_or_else(e)? {
        (
            b.bits(8).ok_or_else(e)?,
            b.bits(8).ok_or_else(e)?,
            b.bits(8).ok_or_else(e)?,
        )
    } else {
        (2, 2, 2)
    };
    (s.colour.primaries, s.colour.transfer, s.colour.matrix) =
        (Some(cp as u8), Some(tc as u8), Some(mc as u8));
    if mono {
        s.colour.full_range = Some(b.flag().ok_or_else(e)?);
        s.colour.chroma_location = Some(CHROMA_LOC_UNSPECIFIED);
        s.chroma_format = Some(0);
    } else {
        let (sx, sy);
        if cp == 1 && tc == 13 && mc == 0 {
            // sRGB: full range 4:4:4.
            s.colour.full_range = Some(true);
            (sx, sy) = (0, 0);
        } else {
            s.colour.full_range = Some(b.flag().ok_or_else(e)?);
            (sx, sy) = match profile {
                0 => (1, 1),
                1 => (0, 0),
                _ if s.bit_depth == 12 => {
                    let x = b.bits(1).ok_or_else(e)?;
                    let y = if x == 1 { b.bits(1).ok_or_else(e)? } else { 0 };
                    (x, y)
                }
                _ => (1, 0),
            };
        }
        let position = if sx == 1 && sy == 1 {
            b.bits(2).ok_or_else(e)?
        } else {
            0
        };
        // chroma_sample_position: 1 vertical (left), 2 colocated (top-left), else unknown.
        s.colour.chroma_location = Some(match position {
            1 => CHROMA_LOC_LEFT,
            2 => CHROMA_LOC_TOPLEFT,
            _ => CHROMA_LOC_UNSPECIFIED,
        });
        b.bit().ok_or_else(e)?; // separate_uv_delta_q
        s.chroma_format = match (sx, sy) {
            (1, 1) => Some(1),
            (1, 0) => Some(2),
            (0, 0) => Some(3),
            _ => None,
        };
    }
    s.film_grain = Some(b.flag().ok_or_else(e)?);
    if let Some((time_scale, num_units, ticks)) = timing {
        s.frame_rate = ratio(
            u64::from(time_scale),
            u64::from(num_units) * (u64::from(ticks) + 1),
        );
    }
    s.field_order = Some(FIELD_PROGRESSIVE);
    s.reorder = Some(0);
    Ok(s)
}

/// HDR metadata OBUs: type 1 content light level, type 2 mastering display (0.16 chromaticity, 24.8 max and 18.14
/// min luminance, converted to the ABI's 0.00002 / 0.0001 units).
fn metadata(s: &mut Stream, d: &[u8]) {
    let mut p = 0;
    let Some(kind) = leb128(d, &mut p) else {
        return;
    };
    let pl = &d[p..];
    let u16at = |i: usize| u64::from(u16::from_be_bytes([pl[i], pl[i + 1]]));
    let u32at = |i: usize| u64::from(u32::from_be_bytes([pl[i], pl[i + 1], pl[i + 2], pl[i + 3]]));
    let scale = |v: u64, num: u64, den: u64| (v * num + den / 2) / den;
    if kind == 1 && pl.len() >= 4 {
        s.sei_cll = Some((u16at(0) as u16, u16at(2) as u16));
    } else if kind == 2 && pl.len() >= 24 {
        let mut primaries = [0u16; 8];
        for (i, v) in primaries.iter_mut().enumerate() {
            *v = scale(u16at(2 * i), 50_000, 65_536).min(u64::from(u16::MAX)) as u16;
        }
        s.sei_mastering = Some(Mastering {
            primaries,
            max: scale(u32at(16), 10_000, 256).min(u64::from(u32::MAX)) as u32,
            min: scale(u32at(20), 10_000, 16_384) as u32,
        });
    }
}

pub fn parse(extradata: &[u8], frame: &[u8]) -> Parsed {
    // av1C: marker bit set in the first byte, 4 header bytes, then configOBUs.
    let config = if extradata.first().is_some_and(|b| b & 0x80 != 0) {
        extradata.get(4..).unwrap_or(&[])
    } else {
        extradata
    };
    let frame_obus = obus(frame);
    let header = obus(config)
        .into_iter()
        .chain(frame_obus.iter().copied())
        .find(|o| o.0 == OBU_SEQUENCE_HEADER)
        .ok_or(Fail::Data)?;
    let mut s = sequence_header(header.1)?;
    for (_, d) in frame_obus.iter().filter(|o| o.0 == OBU_METADATA) {
        metadata(&mut s, d);
    }
    Ok(s)
}
