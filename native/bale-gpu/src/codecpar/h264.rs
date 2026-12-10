//! H.264: the SPS (with VUI) through `h264-reader`, our own avcC record, SEI (HDR10, pic_timing) and the first
//! slice header (field parity / POC delta) for the field order of interlaced streams.

use super::nal::{self, Bits};
use super::{
    CHROMA_LOC_UNSPECIFIED, FIELD_BB, FIELD_PROGRESSIVE, FIELD_TT, Fail, PROFILE_H264_CONSTRAINED,
    PROFILE_H264_INTRA, Parsed, Stream, hdr_sei, ratio,
};
use h264_reader::nal::sps::{
    AspectRatioInfo, ChromaFormat, FrameMbsFlags, PicOrderCntType, SeqParameterSet, SpsError,
};
use h264_reader::rbsp::BitReader;

/// An AVCDecoderConfigurationRecord (configurationVersion 1) as opposed to Annex B extradata.
pub fn is_avcc(d: &[u8]) -> bool {
    d.len() >= 7 && d[0] == 1
}

/// SPS and PPS NAL units of an avcC record (bounded by the record).
fn avcc_units(d: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut p = 5;
    for count_mask in [0x1F, 0xFF] {
        let Some(&count) = d.get(p) else { break };
        p += 1;
        for _ in 0..(count & count_mask) {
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
            out.push(unit);
            p += len;
        }
    }
    out
}

/// An SPS NAL unit within the parameter-set size bound; larger ones are skipped (and left out of the hash).
fn is_sps(n: &[u8]) -> bool {
    nal_type(n) == 7 && n.len() <= nal::MAX_SMALL_NAL
}

fn nal_type(n: &[u8]) -> u8 {
    n.first().map_or(0, |h| h & 0x1F)
}

/// Parses one SPS NAL unit (header byte included); the lenient retry for a level too low for the picture size.
fn parse_sps(nal_unit: &[u8]) -> Result<(SeqParameterSet, bool), Fail> {
    if nal_unit.len() < 4 || nal_unit.len() > nal::MAX_SMALL_NAL {
        return Err(Fail::Data);
    }
    let rbsp = nal::unescape(&nal_unit[1..]);
    match SeqParameterSet::from_bits(BitReader::new(&rbsp[..])) {
        Ok(s) => Ok((s, false)),
        // h264-reader rejects a picture larger than the level's MaxFS; FFmpeg accepts it. Retry with level_idc 62
        // (largest MaxFS) and report the stream's own level.
        Err(SpsError::FieldValueTooLarge {
            name: "pic_size_in_map_units",
            ..
        }) => {
            let mut patched = rbsp.clone();
            let original = patched[2];
            patched[2] = 62;
            let mut s =
                SeqParameterSet::from_bits(BitReader::new(&patched[..])).map_err(|_| Fail::Data)?;
            s.level_idc = original;
            Ok((s, true))
        }
        Err(_) => Err(Fail::Data),
    }
}

/// Table A-1 MaxDpbMbs (level 1b = 11 with constraint_set3 in Baseline/Main/Extended).
fn max_dpb_mbs(level: u8, profile: u8, set3: bool) -> Option<u64> {
    if level == 11 && set3 && matches!(profile, 66 | 77 | 88) {
        return Some(396);
    }
    Some(match level {
        9 | 10 => 396,
        11 => 900,
        12 | 13 | 20 => 2376,
        21 => 4752,
        22 | 30 => 8100,
        31 => 18000,
        32 => 20480,
        40 | 41 => 32768,
        42 => 34816,
        50 => 110_400,
        51 | 52 => 184_320,
        60..=62 => 696_320,
        _ => return None,
    })
}

/// Pictures the decoder keeps, current one included: the VUI max_dec_frame_buffering, else MaxDpbMbs over the
/// frame size (at most 16), never fewer than max_num_ref_frames, + 1 (the wrapper's D3D11DecoderPoolSize rule).
fn dpb(sps: &SeqParameterSet) -> Option<u8> {
    let idc: u8 = sps.profile_idc.into();
    let frame_only = matches!(sps.frame_mbs_flags, FrameMbsFlags::Frames);
    let restriction = sps
        .vui_parameters
        .as_ref()
        .and_then(|v| v.bitstream_restrictions.as_ref());
    let buffer = match restriction {
        Some(r) if r.max_dec_frame_buffering <= 16 => Some(r.max_dec_frame_buffering),
        _ => {
            let mbs = (u64::from(sps.pic_width_in_mbs_minus1) + 1)
                * (u64::from(sps.pic_height_in_map_units_minus1) + 1)
                * if frame_only { 1 } else { 2 };
            max_dpb_mbs(sps.level_idc, idc, sps.constraint_flags.flag3())
                .map(|m| (m / mbs).min(16) as u32)
        }
    }?;
    let buffer = buffer.max(sps.max_num_ref_frames);
    (1..=16).contains(&buffer).then(|| buffer as u8 + 1)
}

/// Field order from the first slice: a field picture's parity, or a frame's bottom-minus-top POC delta.
fn slice_field_order(sps: &SeqParameterSet, units: &[&[u8]]) -> Option<u8> {
    let pps = units
        .iter()
        .find(|n| nal_type(n) == 8 && n.len() <= nal::MAX_SMALL_NAL)?;
    let pr = nal::unescape(&pps[1..]);
    let mut b = Bits::new(&pr);
    b.ue()?; // pic_parameter_set_id
    b.ue()?; // seq_parameter_set_id
    b.bit()?; // entropy_coding_mode_flag
    let bottom_present = b.flag()?;
    let slice = units.iter().find(|n| matches!(nal_type(n), 1 | 5))?;
    let idr = nal_type(slice) == 5;
    let sr = nal::unescape(&slice[1..slice.len().min(1 + nal::SLICE_HEADER_BYTES)]);
    let mut b = Bits::new(&sr);
    b.ue()?; // first_mb_in_slice
    b.ue()?; // slice_type
    b.ue()?; // pic_parameter_set_id
    if sps.chroma_info.separate_colour_plane_flag {
        b.bits(2)?; // colour_plane_id
    }
    b.bits(u32::from(sps.log2_max_frame_num_minus4) + 4)?;
    if b.flag()? {
        // field_pic_flag: bottom_field_flag gives the parity of the first field.
        return Some(if b.flag()? { FIELD_BB } else { FIELD_TT });
    }
    if idr {
        b.ue()?; // idr_pic_id
    }
    if let PicOrderCntType::TypeZero {
        log2_max_pic_order_cnt_lsb_minus4,
    } = sps.pic_order_cnt
    {
        b.bits(u32::from(log2_max_pic_order_cnt_lsb_minus4) + 4)?;
        if bottom_present {
            return Some(if b.se()? < 0 { FIELD_BB } else { FIELD_TT });
        }
    }
    None
}

/// SEI pic_timing pic_struct, read only when the VUI has no HRD (whose delay fields come first and need the HRD's
/// lengths).
fn pic_struct_field_order(sps: &SeqParameterSet, units: &[&[u8]]) -> Option<u8> {
    let vui = sps.vui_parameters.as_ref()?;
    if !vui.pic_struct_present_flag
        || vui.nal_hrd_parameters.is_some()
        || vui.vcl_hrd_parameters.is_some()
    {
        return None;
    }
    let mut order = None;
    for n in units
        .iter()
        .filter(|n| nal_type(n) == 6 && n.len() <= nal::MAX_SMALL_NAL)
    {
        let r = nal::unescape(&n[1..]);
        if let Some((_, pl)) = nal::sei_messages(&r).into_iter().find(|m| m.0 == 1) {
            order = match pl.first().map(|b| b >> 4) {
                Some(1 | 3 | 5) => Some(FIELD_TT),
                Some(2 | 4 | 6) => Some(FIELD_BB),
                Some(0) => Some(FIELD_PROGRESSIVE),
                _ => None,
            };
        }
    }
    order
}

/// Table E-1 sample aspect ratio, `None` when unspecified or zero.
fn sar(ar: &AspectRatioInfo) -> Option<(u32, u32)> {
    let (a, b) = match ar {
        AspectRatioInfo::Unspecified => None,
        other => other.get(),
    }?;
    ratio(u64::from(a), u64::from(b))
}

pub fn parse(extradata: &[u8], frame: &[u8], nal_length_size: u8) -> Parsed {
    let params: Vec<&[u8]> = if is_avcc(extradata) {
        avcc_units(extradata)
    } else {
        nal::annexb(extradata)
    };
    let frame_units = nal::split(frame, nal_length_size);
    // Parameter sets from the record when it has an SPS, else in-band from the keyframe.
    let source: Vec<&[u8]> = if params.iter().any(|n| is_sps(n)) {
        params.iter().chain(frame_units.iter()).copied().collect()
    } else {
        frame_units.clone()
    };
    let sps_units: Vec<&[u8]> = source.iter().copied().filter(|n| is_sps(n)).collect();
    if sps_units.is_empty() {
        let subset = params
            .iter()
            .chain(frame_units.iter())
            .any(|n| nal_type(n) == 15);
        return Err(if subset {
            Fail::Unsupported
        } else {
            Fail::Data
        });
    }
    // The record's SPSs (or the keyframe's when the record has none) are the ones hashed and sized.
    let hashed: Vec<&[u8]> = if params.iter().any(|n| is_sps(n)) {
        params.iter().copied().filter(|n| is_sps(n)).collect()
    } else {
        sps_units.clone()
    };
    let (sps, lenient) = parse_sps(sps_units[0])?;
    let mut s = Stream {
        sps_hash: hashed
            .iter()
            .fold(nal::FNV_OFFSET, |h, n| nal::fnv1a(h, n))
            .max(1),
        level_lenient: lenient,
        ..Stream::default()
    };
    let idc: u8 = sps.profile_idc.into();
    let cf = sps.constraint_flags;
    let mut profile = i32::from(idc);
    if idc == 66 && cf.flag1() {
        profile |= PROFILE_H264_CONSTRAINED;
    }
    if matches!(idc, 110 | 122 | 244) && cf.flag3() {
        profile |= PROFILE_H264_INTRA;
    }
    s.profile = Some(profile);
    s.level = Some(
        if sps.level_idc == 11 && cf.flag3() && matches!(idc, 66 | 77 | 88) {
            9
        } else {
            i32::from(sps.level_idc)
        },
    );
    let (w, h) = sps.pixel_dimensions().map_err(|_| Fail::Data)?;
    (s.width, s.height) = (w, h);
    let frame_only = matches!(sps.frame_mbs_flags, FrameMbsFlags::Frames);
    s.coded_width = (sps.pic_width_in_mbs_minus1 + 1).saturating_mul(16);
    s.coded_height =
        (sps.pic_height_in_map_units_minus1 + 1).saturating_mul(if frame_only { 16 } else { 32 });
    s.bit_depth = sps.chroma_info.bit_depth_luma_minus8 + 8;
    s.chroma_format = Some(match sps.chroma_info.chroma_format {
        ChromaFormat::Monochrome => 0,
        ChromaFormat::YUV422 => 2,
        ChromaFormat::YUV444 => 3,
        _ => 1,
    });
    s.interlaced = !frame_only;
    if let Some(vui) = &sps.vui_parameters {
        s.sar = vui.aspect_ratio_info.as_ref().and_then(sar);
        if let Some(vst) = &vui.video_signal_type {
            s.colour.full_range = Some(vst.video_full_range_flag);
            if let Some(cd) = &vst.colour_description {
                s.colour.primaries = Some(cd.colour_primaries);
                s.colour.transfer = Some(cd.transfer_characteristics);
                s.colour.matrix = Some(cd.matrix_coefficients);
            }
        }
        if let Some(cl) = &vui.chroma_loc_info {
            // chroma_sample_loc_type 0..5 = AVChromaLocation 1..6.
            s.colour.chroma_location = Some(match cl.chroma_sample_loc_type_top_field {
                t @ 0..=5 => t as u8 + 1,
                _ => CHROMA_LOC_UNSPECIFIED,
            });
        }
        if let Some(t) = &vui.timing_info
            && t.fixed_frame_rate_flag
        {
            s.frame_rate = ratio(u64::from(t.time_scale), 2 * u64::from(t.num_units_in_tick));
        }
        s.reorder = vui
            .bitstream_restrictions
            .as_ref()
            .map(|r| r.max_num_reorder_frames.min(u32::from(u8::MAX)) as u8);
    }
    // The largest DPB over the hashed SPSs, as the wrapper's walker.
    s.dpb = hashed
        .iter()
        .filter_map(|n| parse_sps(n).ok().and_then(|(sps, _)| dpb(&sps)))
        .max();
    s.field_order = Some(if frame_only {
        FIELD_PROGRESSIVE
    } else {
        match pic_struct_field_order(&sps, &frame_units)
            .or_else(|| slice_field_order(&sps, &source))
        {
            Some(order) => order,
            None => super::FIELD_UNKNOWN,
        }
    });
    for n in frame_units
        .iter()
        .filter(|n| nal_type(n) == 6 && n.len() <= nal::MAX_SMALL_NAL)
    {
        let r = nal::unescape(&n[1..]);
        for (t, pl) in nal::sei_messages(&r) {
            hdr_sei(&mut s, t, pl);
        }
    }
    Ok(s)
}
