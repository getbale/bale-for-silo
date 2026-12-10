//! HEVC: the SPS (with VUI) through `scuffle-h265`, our own hvcC record and SEI (HDR10).

use super::nal;
use super::{
    CHROMA_LOC_UNSPECIFIED, FIELD_PROGRESSIVE, FIELD_UNKNOWN, Fail, Parsed, Stream, hdr_sei, ratio,
};
use scuffle_h265::{AspectRatioInfo, SpsNALUnit};

/// An HEVCDecoderConfigurationRecord as opposed to Annex B extradata (which starts 00 00 00 01 or 00 00 01).
pub fn is_hvcc(d: &[u8]) -> bool {
    d.len() > 22 && (d[0] != 0 || d[1] != 0 || d[2] > 1)
}

/// The NAL units of an hvcC's arrays (bounded by the record).
fn hvcc_units(d: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut p = 23;
    for _ in 0..d[22] {
        let Some(n) = d
            .get(p + 1..p + 3)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
        else {
            return out;
        };
        p += 3;
        for _ in 0..n {
            let Some(len) = d
                .get(p..p + 2)
                .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
            else {
                return out;
            };
            p += 2;
            let Some(unit) = d.get(p..p + len) else {
                return out;
            };
            if out.len() < nal::MAX_UNITS {
                out.push(unit);
            }
            p += len;
        }
    }
    out
}

/// An SPS NAL unit within the parameter-set size bound; larger ones are skipped (and left out of the hash).
fn is_sps(n: &[u8]) -> bool {
    nal_type(n) == 33 && n.len() <= nal::MAX_SMALL_NAL
}

fn nal_type(n: &[u8]) -> u8 {
    if n.len() > 2 {
        (n[0] >> 1) & 0x3F
    } else {
        0xFF
    }
}

/// Table E.1 (the same as H.264's).
const SAR: [(u32, u32); 17] = [
    (0, 0),
    (1, 1),
    (12, 11),
    (10, 11),
    (16, 11),
    (40, 33),
    (24, 11),
    (20, 11),
    (32, 11),
    (80, 33),
    (18, 11),
    (15, 11),
    (64, 33),
    (160, 99),
    (4, 3),
    (3, 2),
    (2, 1),
];

fn parse_sps(unit: &[u8]) -> Result<scuffle_h265::SpsRbsp, Fail> {
    if unit.len() > nal::MAX_SMALL_NAL {
        return Err(Fail::Data);
    }
    // scuffle-h265 0.2.2 subtracts unchecked in places (e.g. `ctb_log2_size_y - min_tb_log2_size_y` for a corrupt
    // SPS whose transform block is larger than its CTB), which panics with overflow checks on; contain it here so
    // the parser itself never unwinds (the exports catch panics too).
    std::panic::catch_unwind(|| SpsNALUnit::parse(unit))
        .map_err(|_| Fail::Data)?
        .map(|s| s.rbsp)
        .map_err(|_| Fail::Data)
}

/// Pictures the decoder keeps: the largest sps_max_dec_pic_buffering_minus1 + 1 (the wrapper's rule).
fn dpb(sps: &scuffle_h265::SpsRbsp) -> Option<u8> {
    let v = sps
        .sub_layer_ordering_info
        .sps_max_dec_pic_buffering_minus1
        .iter()
        .max()?
        + 1;
    (1..=16).contains(&v).then_some(v as u8)
}

pub fn parse(extradata: &[u8], frame: &[u8], nal_length_size: u8) -> Parsed {
    let params = if is_hvcc(extradata) {
        hvcc_units(extradata)
    } else {
        nal::annexb(extradata)
    };
    let frame_units = nal::split(frame, nal_length_size);
    let from_record = params.iter().any(|n| is_sps(n));
    let hashed: Vec<&[u8]> = if from_record { &params } else { &frame_units }
        .iter()
        .copied()
        .filter(|n| is_sps(n))
        .collect();
    let Some(&first) = hashed.first() else {
        return Err(Fail::Data);
    };
    let sps = parse_sps(first)?;
    let gp = &sps.profile_tier_level.general_profile;
    if gp.profile_space != 0 {
        return Err(Fail::Unsupported);
    }
    let mut s = Stream {
        sps_hash: hashed
            .iter()
            .fold(nal::FNV_OFFSET, |h, n| nal::fnv1a(h, n))
            .max(1),
        profile: Some(i32::from(gp.profile_idc)),
        level: gp.level_idc.map(i32::from),
        ..Stream::default()
    };
    // scuffle-h265's cropped_width/height subtract unchecked (a huge conformance window wraps to a small
    // crop); check the window ourselves: (left + right) * SubWidthC must be below the coded width, likewise
    // for the height with SubHeightC.
    let cw = &sps.conformance_window;
    let crop = |a: u64, b: u64, sub: u8, full: u64| {
        a.checked_add(b)?
            .checked_mul(u64::from(sub))
            .filter(|c| *c < full)
            .map(|c| full - c)
    };
    let width = crop(
        cw.conf_win_left_offset,
        cw.conf_win_right_offset,
        sps.sub_width_c(),
        sps.pic_width_in_luma_samples.get(),
    )
    .ok_or(Fail::Data)?;
    let height = crop(
        cw.conf_win_top_offset,
        cw.conf_win_bottom_offset,
        sps.sub_height_c(),
        sps.pic_height_in_luma_samples.get(),
    )
    .ok_or(Fail::Data)?;
    s.width = u32::try_from(width).map_err(|_| Fail::Data)?;
    s.height = u32::try_from(height).map_err(|_| Fail::Data)?;
    s.coded_width = u32::try_from(sps.pic_width_in_luma_samples.get()).map_err(|_| Fail::Data)?;
    s.coded_height = u32::try_from(sps.pic_height_in_luma_samples.get()).map_err(|_| Fail::Data)?;
    s.bit_depth = sps.bit_depth_y();
    s.chroma_format = Some(sps.chroma_format_idc.min(3));
    s.field_order = Some(FIELD_PROGRESSIVE);
    let sl = &sps.sub_layer_ordering_info;
    s.reorder = sl
        .sps_max_num_reorder_pics
        .last()
        .map(|v| (*v).min(u64::from(u8::MAX)) as u8);
    if let Some(vui) = &sps.vui_parameters {
        s.sar = match &vui.aspect_ratio_info {
            AspectRatioInfo::ExtendedSar {
                sar_width,
                sar_height,
            } => ratio(u64::from(*sar_width), u64::from(*sar_height)),
            AspectRatioInfo::Predefined(idc) => {
                SAR.get(usize::from(idc.0)).copied().filter(|r| r.0 > 0)
            }
        };
        let vst = &vui.video_signal_type;
        s.colour.full_range = Some(vst.video_full_range_flag);
        // scuffle-h265 stores 2 (unspecified) when colour_description is absent.
        s.colour.primaries = Some(vst.colour_primaries);
        s.colour.transfer = Some(vst.transfer_characteristics);
        s.colour.matrix = Some(vst.matrix_coeffs);
        if let Some(cl) = &vui.chroma_loc_info {
            s.colour.chroma_location = Some(match cl.top_field {
                t @ 0..=5 => t as u8 + 1,
                _ => CHROMA_LOC_UNSPECIFIED,
            });
        }
        if vui.field_seq_flag {
            // Each picture is a field; the order is in the pictures' SEI, not read here.
            s.field_order = Some(FIELD_UNKNOWN);
            s.interlaced = true;
        }
        if let Some(t) = &vui.vui_timing_info {
            s.frame_rate = ratio(
                u64::from(t.time_scale.get()),
                u64::from(t.num_units_in_tick.get()),
            );
        }
    }
    s.dpb = hashed
        .iter()
        .filter_map(|n| parse_sps(n).ok().as_ref().and_then(dpb))
        .max();
    for n in frame_units
        .iter()
        .filter(|n| nal_type(n) == 39 && n.len() <= nal::MAX_SMALL_NAL)
    {
        let r = nal::unescape(&n[2..]);
        for (t, pl) in nal::sei_messages(&r) {
            hdr_sei(&mut s, t, pl);
        }
    }
    Ok(s)
}
