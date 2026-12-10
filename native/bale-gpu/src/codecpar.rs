//! Video codec parameters C ABI (`bale_codecpar_*`, ABI 1, `include/bale_codecpar.h`): what the FFmpegInteropX
//! wrapper takes from FFmpeg's `AVCodecParameters` and stream side data, derived from the container's values, the
//! codec configuration record and the first keyframe, without FFmpeg.
//!
//! Parsers: H.264 SPS/VUI through `h264-reader` (with a lenient retry for SPSs whose level is too low for their
//! picture size, which FFmpeg accepts), HEVC SPS/VUI through `scuffle-h265`; our own code for the avcC/hvcC/av1C/
//! vpcC records, the AV1 sequence header and metadata OBUs, VP9's uncompressed header, MPEG-2's sequence headers,
//! SEI (HDR10, pic_timing) and the Dolby Vision configuration record. Precedence follows FFmpeg as measured
//! (REPORT in the phase-out research): container colour, SAR, frame rate, field order and HDR10 static metadata
//! first, else the bitstream; `full_range_pix_fmt` from the bitstream's range.
//!
//! Every export catches panics and returns `E_DATA`. Nothing is kept between calls; the keyframe state lives in the
//! caller's [`BaleVideoParams`].

mod av1;
mod h264;
mod hevc;
mod mpeg2;
pub(crate) mod nal;
mod vp9;

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Returned by [`bale_codecpar_abi_version`]; bumped whenever a `bale_codecpar_*` export changes incompatibly.
pub const ABI_VERSION: u32 = 1;

pub const OK: i32 = 0;
pub const SAME: i32 = 1;
pub const CHANGED: i32 = 2;
pub const E_ARG: i32 = -1;
pub const E_DATA: i32 = -2;
pub const E_UNSUPPORTED: i32 = -3;

pub const MAX_EXTRADATA: u64 = 1 << 20;
pub const MAX_PACKET: u64 = 64 << 20;
pub const MAX_DOVI_RECORD: u64 = 1024;

pub const CODEC_H264: u32 = 1;
pub const CODEC_HEVC: u32 = 2;
pub const CODEC_AV1: u32 = 3;
pub const CODEC_VP9: u32 = 4;
pub const CODEC_VP8: u32 = 5;
pub const CODEC_MPEG2: u32 = 6;
pub const CODEC_VC1: u32 = 7;
pub const CODEC_WMV3: u32 = 8;
pub const CODEC_MPEG4: u32 = 9;

pub const PROFILE_UNKNOWN: i32 = -99;
pub const PROFILE_H264_CONSTRAINED: i32 = 0x200;
pub const PROFILE_H264_INTRA: i32 = 0x800;
pub const LEVEL_UNKNOWN: i32 = -99;

pub const UNSET: u8 = 0xFF;

pub const CONTAINER_SIZE_1: u32 = 112;
pub const PARAMS_SIZE_1: u32 = 192;

pub const VP_PROFILE: u32 = 1 << 0;
pub const VP_LEVEL: u32 = 1 << 1;
pub const VP_SIZE: u32 = 1 << 2;
pub const VP_CODED_SIZE: u32 = 1 << 3;
pub const VP_SAR: u32 = 1 << 4;
pub const VP_FRAME_RATE: u32 = 1 << 5;
pub const VP_BIT_DEPTH: u32 = 1 << 6;
pub const VP_CHROMA_FORMAT: u32 = 1 << 7;
pub const VP_COLOUR: u32 = 1 << 8;
pub const VP_BITSTREAM_COLOUR: u32 = 1 << 9;
pub const VP_CHROMA_LOCATION: u32 = 1 << 10;
pub const VP_FIELD_ORDER: u32 = 1 << 11;
pub const VP_NAL_LENGTH_SIZE: u32 = 1 << 12;
pub const VP_DPB: u32 = 1 << 13;
pub const VP_REORDER: u32 = 1 << 14;
pub const VP_MASTERING: u32 = 1 << 15;
pub const VP_CLL: u32 = 1 << 16;
pub const VP_DOVI: u32 = 1 << 17;
pub const VP_FIRST_FRAME_HDR: u32 = 1 << 18;
pub const VP_FILM_GRAIN: u32 = 1 << 19;

pub const CF_PRIMARIES: u32 = 1 << 0;
pub const CF_TRANSFER: u32 = 1 << 1;
pub const CF_MATRIX: u32 = 1 << 2;
pub const CF_RANGE: u32 = 1 << 3;
pub const CF_SAR: u32 = 1 << 4;
pub const CF_FRAME_RATE: u32 = 1 << 5;
pub const CF_CHROMA_LOCATION: u32 = 1 << 6;
pub const CF_FIELD_ORDER: u32 = 1 << 7;

/// AVFieldOrder values.
pub const FIELD_UNKNOWN: u8 = 0;
pub const FIELD_PROGRESSIVE: u8 = 1;
pub const FIELD_TT: u8 = 2;
pub const FIELD_BB: u8 = 3;
pub const FIELD_TB: u8 = 4;
pub const FIELD_BT: u8 = 5;

/// AVChromaLocation values.
pub const CHROMA_LOC_UNSPECIFIED: u8 = 0;
pub const CHROMA_LOC_LEFT: u8 = 1;
pub const CHROMA_LOC_CENTER: u8 = 2;
pub const CHROMA_LOC_TOPLEFT: u8 = 3;
pub const CHROMA_LOC_TOP: u8 = 4;

/// What the container says. Layout matches `include/bale_codecpar.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BaleContainerVideo {
    pub struct_size: u32,
    pub codec: u32,
    pub width: u32,
    pub height: u32,
    pub sar_num: u32,
    pub sar_den: u32,
    pub frame_rate_num: u32,
    pub frame_rate_den: u32,
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub range: u8,
    pub chroma_siting_h: u8,
    pub chroma_siting_v: u8,
    pub flag_interlaced: u8,
    pub field_order: u8,
    pub has_mastering: u8,
    pub has_cll: u8,
    pub reserved0: [u8; 2],
    pub mastering_primaries: [u16; 8],
    pub mastering_max: u32,
    pub mastering_min: u32,
    pub max_cll: u16,
    pub max_fall: u16,
    pub dovi_record: *const u8,
    pub dovi_record_size: u64,
    pub reserved1: [u32; 6],
}

impl Default for BaleContainerVideo {
    /// Nothing stated (every 8-bit field UNSET), ABI 1 size.
    fn default() -> Self {
        Self {
            struct_size: CONTAINER_SIZE_1,
            codec: 0,
            width: 0,
            height: 0,
            sar_num: 0,
            sar_den: 0,
            frame_rate_num: 0,
            frame_rate_den: 0,
            primaries: UNSET,
            transfer: UNSET,
            matrix: UNSET,
            range: UNSET,
            chroma_siting_h: UNSET,
            chroma_siting_v: UNSET,
            flag_interlaced: UNSET,
            field_order: UNSET,
            has_mastering: 0,
            has_cll: 0,
            reserved0: [0; 2],
            mastering_primaries: [0; 8],
            mastering_max: 0,
            mastering_min: 0,
            max_cll: 0,
            max_fall: 0,
            dovi_record: core::ptr::null(),
            dovi_record_size: 0,
            reserved1: [0; 6],
        }
    }
}

/// Derived parameters. Layout matches `include/bale_codecpar.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaleVideoParams {
    pub struct_size: u32,
    pub valid: u32,
    pub profile: i32,
    pub level: i32,
    pub width: u32,
    pub height: u32,
    pub coded_width: u32,
    pub coded_height: u32,
    pub sar_num: u32,
    pub sar_den: u32,
    pub frame_rate_num: u32,
    pub frame_rate_den: u32,
    pub bit_depth: u8,
    pub chroma_format: u8,
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub range: u8,
    pub bitstream_primaries: u8,
    pub bitstream_transfer: u8,
    pub bitstream_matrix: u8,
    pub bitstream_range: u8,
    pub chroma_location: u8,
    pub field_order: u8,
    pub full_range_pix_fmt: u8,
    pub nal_length_size: u8,
    pub dpb_size: u8,
    pub reorder_frames: u8,
    pub has_mastering: u8,
    pub has_cll: u8,
    pub first_frame_has_mastering: u8,
    pub first_frame_has_cll: u8,
    pub mastering_primaries: [u16; 8],
    pub mastering_max: u32,
    pub mastering_min: u32,
    pub max_cll: u16,
    pub max_fall: u16,
    pub has_dovi: u8,
    pub dv_version_major: u8,
    pub dv_version_minor: u8,
    pub dv_profile: u8,
    pub dv_level: u8,
    pub dv_rpu_present: u8,
    pub dv_el_present: u8,
    pub dv_bl_present: u8,
    pub dv_bl_compat_id: u8,
    pub film_grain: u8,
    pub level_lenient: u8,
    pub interlaced_coding: u8,
    pub codec: u32,
    pub parameter_set_hash: u64,
    pub container_fields: u32,
    pub reserved0: u32,
    pub first_frame_mastering_primaries: [u16; 8],
    pub first_frame_mastering_max: u32,
    pub first_frame_mastering_min: u32,
    pub first_frame_max_cll: u16,
    pub first_frame_max_fall: u16,
    pub reserved1: [u32; 9],
}

impl Default for BaleVideoParams {
    /// All zero with the ABI 1 size and unknown profile/level.
    fn default() -> Self {
        Self {
            struct_size: PARAMS_SIZE_1,
            valid: 0,
            profile: PROFILE_UNKNOWN,
            level: LEVEL_UNKNOWN,
            width: 0,
            height: 0,
            coded_width: 0,
            coded_height: 0,
            sar_num: 0,
            sar_den: 0,
            frame_rate_num: 0,
            frame_rate_den: 0,
            bit_depth: 0,
            chroma_format: 0,
            primaries: 2,
            transfer: 2,
            matrix: 2,
            range: 0,
            bitstream_primaries: 2,
            bitstream_transfer: 2,
            bitstream_matrix: 2,
            bitstream_range: 0,
            chroma_location: 0,
            field_order: 0,
            full_range_pix_fmt: 0,
            nal_length_size: 0,
            dpb_size: 0,
            reorder_frames: 0,
            has_mastering: 0,
            has_cll: 0,
            first_frame_has_mastering: 0,
            first_frame_has_cll: 0,
            mastering_primaries: [0; 8],
            mastering_max: 0,
            mastering_min: 0,
            max_cll: 0,
            max_fall: 0,
            has_dovi: 0,
            dv_version_major: 0,
            dv_version_minor: 0,
            dv_profile: 0,
            dv_level: 0,
            dv_rpu_present: 0,
            dv_el_present: 0,
            dv_bl_present: 0,
            dv_bl_compat_id: 0,
            film_grain: 0,
            level_lenient: 0,
            interlaced_coding: 0,
            codec: 0,
            parameter_set_hash: 0,
            container_fields: 0,
            reserved0: 0,
            first_frame_mastering_primaries: [0; 8],
            first_frame_mastering_max: 0,
            first_frame_mastering_min: 0,
            first_frame_max_cll: 0,
            first_frame_max_fall: 0,
            reserved1: [0; 9],
        }
    }
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(size_of::<BaleContainerVideo>() == CONTAINER_SIZE_1 as usize);
    assert!(offset_of!(BaleContainerVideo, primaries) == 32);
    assert!(offset_of!(BaleContainerVideo, has_mastering) == 40);
    assert!(offset_of!(BaleContainerVideo, mastering_primaries) == 44);
    assert!(offset_of!(BaleContainerVideo, mastering_max) == 60);
    assert!(offset_of!(BaleContainerVideo, max_fall) == 70);
    assert!(offset_of!(BaleContainerVideo, dovi_record) == 72);
    assert!(offset_of!(BaleContainerVideo, dovi_record_size) == 80);
    assert!(offset_of!(BaleContainerVideo, reserved1) == 88);
    assert!(size_of::<BaleVideoParams>() == PARAMS_SIZE_1 as usize);
    assert!(offset_of!(BaleVideoParams, bit_depth) == 48);
    assert!(offset_of!(BaleVideoParams, reorder_frames) == 63);
    assert!(offset_of!(BaleVideoParams, mastering_primaries) == 68);
    assert!(offset_of!(BaleVideoParams, has_dovi) == 96);
    assert!(offset_of!(BaleVideoParams, interlaced_coding) == 107);
    assert!(offset_of!(BaleVideoParams, codec) == 108);
    assert!(offset_of!(BaleVideoParams, parameter_set_hash) == 112);
    assert!(offset_of!(BaleVideoParams, container_fields) == 120);
    assert!(offset_of!(BaleVideoParams, first_frame_mastering_primaries) == 128);
    assert!(offset_of!(BaleVideoParams, first_frame_mastering_max) == 144);
    assert!(offset_of!(BaleVideoParams, first_frame_max_fall) == 154);
    assert!(offset_of!(BaleVideoParams, reserved1) == 156);
};

/// Mastering display colour volume: R, G, B, white x/y in 0.00002 units; luminance in 0.0001 cd/m2.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Mastering {
    pub primaries: [u16; 8],
    pub max: u32,
    pub min: u32,
}

/// Bitstream colour description. `None` = absent from the sequence header.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Colour {
    pub primaries: Option<u8>,
    pub transfer: Option<u8>,
    pub matrix: Option<u8>,
    pub full_range: Option<bool>,
    /// AVChromaLocation.
    pub chroma_location: Option<u8>,
}

/// What a codec parser derives from the sequence header(s) and the first keyframe.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stream {
    pub profile: Option<i32>,
    pub level: Option<i32>,
    pub width: u32,
    pub height: u32,
    pub coded_width: u32,
    pub coded_height: u32,
    pub sar: Option<(u32, u32)>,
    pub frame_rate: Option<(u32, u32)>,
    pub bit_depth: u8,
    /// 0 mono, 1 4:2:0, 2 4:2:2, 3 4:4:4; `None` = something else (VP9 4:4:0).
    pub chroma_format: Option<u8>,
    pub colour: Colour,
    /// AVFieldOrder.
    pub field_order: Option<u8>,
    pub interlaced: bool,
    pub dpb: Option<u8>,
    pub reorder: Option<u8>,
    pub level_lenient: bool,
    pub film_grain: Option<bool>,
    pub sei_mastering: Option<Mastering>,
    pub sei_cll: Option<(u16, u16)>,
    /// FNV-1a over the SPS NAL units parsed (H.264/HEVC).
    pub sps_hash: u64,
}

/// Why a parser gave up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fail {
    /// No or unparsable sequence header.
    Data,
    /// A coding ABI 1 does not describe.
    Unsupported,
}

pub(crate) type Parsed = Result<Stream, Fail>;

pub(crate) fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Reduces `n/d` into u32s; `None` when zero or not representable.
pub(crate) fn ratio(n: u64, d: u64) -> Option<(u32, u32)> {
    if n == 0 || d == 0 {
        return None;
    }
    let g = gcd(n, d);
    Some((u32::try_from(n / g).ok()?, u32::try_from(d / g).ok()?))
}

/// SEI 137 (mastering display colour volume) and 144 (content light level), same layout in H.264 and HEVC.
pub(crate) fn hdr_sei(stream: &mut Stream, payload_type: u32, pl: &[u8]) {
    let u16at = |i: usize| u16::from_be_bytes([pl[i], pl[i + 1]]);
    let u32at = |i: usize| u32::from_be_bytes([pl[i], pl[i + 1], pl[i + 2], pl[i + 3]]);
    if payload_type == 137 && pl.len() >= 24 {
        // Coded G, B, R, then the white point; the ABI orders R, G, B, white.
        let c = |i: usize| u16at(2 * i);
        stream.sei_mastering = Some(Mastering {
            primaries: [c(4), c(5), c(0), c(1), c(2), c(3), c(6), c(7)],
            max: u32at(16),
            min: u32at(20),
        });
    } else if payload_type == 144 && pl.len() >= 4 {
        stream.sei_cll = Some((u16at(0), u16at(2)));
    }
}

/// The 4:2:0 default chroma location (left) for H.264/HEVC without VUI chroma_loc_info (FFmpeg's rule).
fn default_chroma_location(codec: u32, stream: &Stream) -> u8 {
    if matches!(codec, CODEC_H264 | CODEC_HEVC) && stream.chroma_format == Some(1) {
        CHROMA_LOC_LEFT
    } else {
        CHROMA_LOC_UNSPECIFIED
    }
}

/// Writes the bitstream-derived fields into `out`, keeping the values `out.container_fields` marks as the
/// container's. Shared by [`video`] (after the container pass) and [`keyframe`] (on a changed SPS).
fn apply_stream(codec: u32, s: &Stream, out: &mut BaleVideoParams) {
    let cf = out.container_fields;
    let mut valid = out.valid
        & !(VP_PROFILE
            | VP_LEVEL
            | VP_SIZE
            | VP_CODED_SIZE
            | VP_BIT_DEPTH
            | VP_CHROMA_FORMAT
            | VP_BITSTREAM_COLOUR
            | VP_DPB
            | VP_REORDER);
    out.profile = s.profile.unwrap_or(PROFILE_UNKNOWN);
    out.level = s.level.unwrap_or(LEVEL_UNKNOWN);
    valid |= if s.profile.is_some() { VP_PROFILE } else { 0 }
        | if s.level.is_some() { VP_LEVEL } else { 0 };
    (out.width, out.height) = (s.width, s.height);
    if s.width > 0 && s.height > 0 {
        valid |= VP_SIZE;
    }
    (out.coded_width, out.coded_height) = (s.coded_width, s.coded_height);
    if s.coded_width > 0 && s.coded_height > 0 {
        valid |= VP_CODED_SIZE;
    }
    out.bit_depth = s.bit_depth;
    if s.bit_depth > 0 {
        valid |= VP_BIT_DEPTH;
    }
    out.chroma_format = s.chroma_format.unwrap_or(0);
    if s.chroma_format.is_some() {
        valid |= VP_CHROMA_FORMAT;
    }
    let c = &s.colour;
    out.bitstream_primaries = c.primaries.unwrap_or(2);
    out.bitstream_transfer = c.transfer.unwrap_or(2);
    out.bitstream_matrix = c.matrix.unwrap_or(2);
    out.bitstream_range = match c.full_range {
        Some(true) => 2,
        Some(false) => 1,
        None => 0,
    };
    if c.primaries.is_some() || c.transfer.is_some() || c.matrix.is_some() || c.full_range.is_some()
    {
        valid |= VP_BITSTREAM_COLOUR;
    }
    if cf & CF_PRIMARIES == 0 {
        out.primaries = out.bitstream_primaries;
    }
    if cf & CF_TRANSFER == 0 {
        out.transfer = out.bitstream_transfer;
    }
    if cf & CF_MATRIX == 0 {
        out.matrix = out.bitstream_matrix;
    }
    if cf & CF_RANGE == 0 {
        out.range = out.bitstream_range;
    }
    valid |= VP_COLOUR;
    if cf & CF_CHROMA_LOCATION == 0 {
        out.chroma_location = c
            .chroma_location
            .unwrap_or_else(|| default_chroma_location(codec, s));
    }
    valid |= VP_CHROMA_LOCATION;
    if cf & CF_FIELD_ORDER == 0 {
        out.field_order = s.field_order.unwrap_or(FIELD_UNKNOWN);
        if s.field_order.is_some() {
            valid |= VP_FIELD_ORDER;
        } else {
            valid &= !VP_FIELD_ORDER;
        }
    }
    if cf & CF_SAR == 0 {
        (out.sar_num, out.sar_den) = s.sar.unwrap_or((0, 0));
        if s.sar.is_some() {
            valid |= VP_SAR;
        } else {
            valid &= !VP_SAR;
        }
    }
    if cf & CF_FRAME_RATE == 0 {
        (out.frame_rate_num, out.frame_rate_den) = s.frame_rate.unwrap_or((0, 0));
        if s.frame_rate.is_some() {
            valid |= VP_FRAME_RATE;
        } else {
            valid &= !VP_FRAME_RATE;
        }
    }
    // FFmpeg's yuvj* formats: 8-bit, non-monochrome H.264/HEVC whose bitstream says full range (the container's
    // range does not change pix_fmt, measured).
    out.full_range_pix_fmt = u8::from(
        matches!(codec, CODEC_H264 | CODEC_HEVC)
            && c.full_range == Some(true)
            && s.bit_depth == 8
            && matches!(s.chroma_format, Some(1..=3)),
    );
    out.dpb_size = s.dpb.unwrap_or(0);
    if s.dpb.is_some() {
        valid |= VP_DPB;
    }
    out.reorder_frames = s.reorder.unwrap_or(0);
    if s.reorder.is_some() {
        valid |= VP_REORDER;
    }
    out.level_lenient = u8::from(s.level_lenient);
    out.interlaced_coding = u8::from(s.interlaced);
    if let Some(grain) = s.film_grain {
        out.film_grain = u8::from(grain);
        valid |= VP_FILM_GRAIN;
    }
    out.parameter_set_hash = s.sps_hash;
    out.valid = valid;
}

/// The container pass: codec, stated colour/SAR/frame rate/chroma siting/field order, HDR10, Dolby Vision.
fn apply_container(c: &BaleContainerVideo, dovi: &[u8], out: &mut BaleVideoParams) {
    out.codec = c.codec;
    let mut cf = 0;
    let mut valid = 0;
    if c.sar_num > 0 && c.sar_den > 0 {
        (out.sar_num, out.sar_den) =
            ratio(u64::from(c.sar_num), u64::from(c.sar_den)).unwrap_or((1, 1));
        cf |= CF_SAR;
        valid |= VP_SAR;
    }
    if c.frame_rate_num > 0 && c.frame_rate_den > 0 {
        (out.frame_rate_num, out.frame_rate_den) =
            ratio(u64::from(c.frame_rate_num), u64::from(c.frame_rate_den)).unwrap_or((0, 0));
        cf |= CF_FRAME_RATE;
        valid |= VP_FRAME_RATE;
    }
    // 2 (unspecified) and UNSET both mean "not stated": FFmpeg then reports the bitstream's value.
    let stated = |v: u8| v != UNSET && v != 2;
    if stated(c.primaries) {
        out.primaries = c.primaries;
        cf |= CF_PRIMARIES;
    }
    if stated(c.transfer) {
        out.transfer = c.transfer;
        cf |= CF_TRANSFER;
    }
    if stated(c.matrix) {
        out.matrix = c.matrix;
        cf |= CF_MATRIX;
    }
    if matches!(c.range, 1 | 2) {
        out.range = c.range;
        cf |= CF_RANGE;
    }
    if cf & (CF_PRIMARIES | CF_TRANSFER | CF_MATRIX | CF_RANGE) != 0 {
        valid |= VP_COLOUR;
    }
    let siting = |v: u8| if v == UNSET { 0 } else { v };
    let (h, v) = (siting(c.chroma_siting_h), siting(c.chroma_siting_v));
    if (h, v) != (0, 0) {
        // Matroska ChromaSitingHorz/Vert: 1 left/top (co-sited), 2 half.
        out.chroma_location = match (h, v) {
            (1, 2) => CHROMA_LOC_LEFT,
            (2, 2) => CHROMA_LOC_CENTER,
            (1, 1) => CHROMA_LOC_TOPLEFT,
            (2, 1) => CHROMA_LOC_TOP,
            _ => CHROMA_LOC_UNSPECIFIED,
        };
        cf |= CF_CHROMA_LOCATION;
        valid |= VP_CHROMA_LOCATION;
    }
    // FFmpeg's Matroska reader uses FieldOrder only with FlagInterlaced 1 (measured: FieldOrder alone is ignored).
    if c.flag_interlaced == 1 {
        let order = match c.field_order {
            1 => Some(FIELD_TT),
            6 => Some(FIELD_BB),
            9 => Some(FIELD_TB),
            14 => Some(FIELD_BT),
            _ => None,
        };
        if let Some(order) = order {
            out.field_order = order;
            cf |= CF_FIELD_ORDER;
            valid |= VP_FIELD_ORDER;
        }
    }
    if c.has_mastering != 0 {
        out.has_mastering = 1;
        out.mastering_primaries = c.mastering_primaries;
        out.mastering_max = c.mastering_max;
        out.mastering_min = c.mastering_min;
        valid |= VP_MASTERING;
    }
    if c.has_cll != 0 {
        out.has_cll = 1;
        out.max_cll = c.max_cll;
        out.max_fall = c.max_fall;
        valid |= VP_CLL;
    }
    if let [major, minor, b2, b3, b4, ..] = *dovi {
        // Dolby Vision configuration record (dvcC/dvvC/dvwC): version, profile(7) level(6) rpu el bl, compat id(4).
        out.has_dovi = 1;
        out.dv_version_major = major;
        out.dv_version_minor = minor;
        out.dv_profile = b2 >> 1;
        out.dv_level = ((b2 & 1) << 5) | (b3 >> 3);
        out.dv_rpu_present = (b3 >> 2) & 1;
        out.dv_el_present = (b3 >> 1) & 1;
        out.dv_bl_present = b3 & 1;
        out.dv_bl_compat_id = b4 >> 4;
        valid |= VP_DOVI;
    }
    out.container_fields = cf;
    out.valid = valid;
}

/// The NAL length size of a configuration record: avcC/hvcC `lengthSizeMinusOne + 1`, 0 for Annex B (no record).
fn nal_length_size(codec: u32, extradata: &[u8]) -> u8 {
    match codec {
        CODEC_H264 if h264::is_avcc(extradata) => (extradata[4] & 3) + 1,
        CODEC_HEVC if hevc::is_hvcc(extradata) => (extradata[21] & 3) + 1,
        _ => 0,
    }
}

/// The whole derivation for safe inputs; `Err` carries the code with `out` holding the container fields.
pub(crate) fn video(
    c: &BaleContainerVideo,
    dovi: &[u8],
    extradata: &[u8],
    frame: &[u8],
    out: &mut BaleVideoParams,
) -> i32 {
    let size = out.struct_size;
    *out = BaleVideoParams {
        struct_size: size,
        ..BaleVideoParams::default()
    };
    apply_container(c, dovi, out);
    if matches!(c.codec, CODEC_H264 | CODEC_HEVC) {
        out.nal_length_size = nal_length_size(c.codec, extradata);
        out.valid |= VP_NAL_LENGTH_SIZE;
    }
    #[cfg(test)]
    if tests::FORCE_PANIC.with(std::cell::Cell::get) {
        panic!("forced parser panic (test)");
    }
    let parsed = match c.codec {
        CODEC_H264 => h264::parse(extradata, frame, out.nal_length_size),
        CODEC_HEVC => hevc::parse(extradata, frame, out.nal_length_size),
        CODEC_AV1 => av1::parse(extradata, frame),
        CODEC_VP9 => vp9::parse(extradata, frame),
        CODEC_MPEG2 => mpeg2::parse(extradata, frame),
        _ => Err(Fail::Unsupported),
    };
    match parsed {
        Ok(s) => {
            apply_stream(c.codec, &s, out);
            // The SEI / metadata OBU scan runs only after a successful parse of a non-empty keyframe.
            if matches!(c.codec, CODEC_H264 | CODEC_HEVC | CODEC_AV1) && !frame.is_empty() {
                out.valid |= VP_FIRST_FRAME_HDR;
            }
            if let Some(m) = s.sei_mastering {
                out.first_frame_has_mastering = 1;
                out.first_frame_mastering_primaries = m.primaries;
                out.first_frame_mastering_max = m.max;
                out.first_frame_mastering_min = m.min;
            }
            if let Some((cll, fall)) = s.sei_cll {
                out.first_frame_has_cll = 1;
                out.first_frame_max_cll = cll;
                out.first_frame_max_fall = fall;
            }
            OK
        }
        Err(Fail::Data) => E_DATA,
        Err(Fail::Unsupported) => E_UNSUPPORTED,
    }
}

/// The SPS NAL units of a packet and their hash (0 when there is none).
fn sps_hash(codec: u32, packet: &[u8], nal_length_size: u8) -> u64 {
    let mut hash = nal::FNV_OFFSET;
    let mut any = false;
    for n in nal::split(packet, nal_length_size) {
        let is_sps = match codec {
            CODEC_H264 => n.first().is_some_and(|h| h & 0x1F == 7),
            _ => n.len() > 2 && (n[0] >> 1) & 0x3F == 33,
        };
        // Oversized units are skipped by the parsers too, so they never count as a change.
        if is_sps && n.len() <= nal::MAX_SMALL_NAL {
            hash = nal::fnv1a(hash, n);
            any = true;
        }
    }
    if any { hash.max(1) } else { 0 }
}

/// Per-keyframe update for safe inputs.
pub(crate) fn keyframe(packet: &[u8], params: &mut BaleVideoParams) -> i32 {
    let codec = params.codec;
    if !matches!(codec, CODEC_H264 | CODEC_HEVC) {
        return OK;
    }
    let hash = sps_hash(codec, packet, params.nal_length_size);
    if hash == 0 {
        return OK;
    }
    if hash == params.parameter_set_hash {
        return SAME;
    }
    let parsed = match codec {
        CODEC_H264 => h264::parse(&[], packet, params.nal_length_size),
        _ => hevc::parse(&[], packet, params.nal_length_size),
    };
    match parsed {
        Ok(s) => {
            apply_stream(codec, &s, params);
            CHANGED
        }
        Err(_) => E_DATA,
    }
}

/// Returns the codec parameters ABI version (1).
#[unsafe(no_mangle)]
pub extern "C" fn bale_codecpar_abi_version() -> u32 {
    ABI_VERSION
}

/// A borrowed input buffer: empty for size 0, `None` for NULL with a size or a size over `limit`.
///
/// # Safety
/// When `size > 0` and `data` is non-null, `data` must point to `size` readable bytes for the call.
unsafe fn input<'a>(data: *const u8, size: u64, limit: u64) -> Option<&'a [u8]> {
    if size == 0 {
        return Some(&[]);
    }
    if data.is_null() || size > limit {
        return None;
    }
    // SAFETY: caller guarantees `data` points to `size` readable bytes; size <= limit fits usize on 64-bit.
    Some(unsafe { core::slice::from_raw_parts(data, usize::try_from(size).ok()?) })
}

/// Derives the stream's parameters from the container fields, the codec configuration and the first keyframe.
/// See `include/bale_codecpar.h`.
///
/// # Safety
/// `container` and `out` must be null or valid for their `struct_size` (at least the ABI 1 size); `out` writable.
/// Each non-null input pointer (including `container->dovi_record`) must point to its size in readable bytes for
/// the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_codecpar_video(
    container: *const BaleContainerVideo,
    extradata: *const u8,
    extradata_size: u64,
    first_frame: *const u8,
    first_frame_size: u64,
    out: *mut BaleVideoParams,
) -> i32 {
    if container.is_null() || out.is_null() {
        return E_ARG;
    }
    // SAFETY: both checked non-null; the caller guarantees they are valid. Reading struct_size first so a short
    // struct is refused before any other field is touched.
    let (c_size, o_size) = unsafe { ((*container).struct_size, (*out).struct_size) };
    if c_size < CONTAINER_SIZE_1 || o_size < PARAMS_SIZE_1 {
        return E_ARG;
    }
    // SAFETY: at least the ABI 1 size is valid (checked above, guaranteed by the caller).
    let c = unsafe { *container };
    // SAFETY: as above, writable for the ABI 1 size.
    let out = unsafe { &mut *out };
    if !(CODEC_H264..=CODEC_MPEG4).contains(&c.codec) {
        return E_ARG;
    }
    // SAFETY: the caller guarantees each pointer covers its size.
    let inputs = unsafe {
        (
            input(extradata, extradata_size, MAX_EXTRADATA),
            input(first_frame, first_frame_size, MAX_PACKET),
            input(c.dovi_record, c.dovi_record_size, MAX_DOVI_RECORD),
        )
    };
    let (Some(extradata), Some(frame), Some(dovi)) = inputs else {
        return E_ARG;
    };
    catch_unwind(AssertUnwindSafe(|| video(&c, dovi, extradata, frame, out))).unwrap_or_else(|_| {
        // A panic may leave *out half-written; give the caller the container fields only.
        *out = BaleVideoParams {
            struct_size: out.struct_size,
            ..BaleVideoParams::default()
        };
        let _ = catch_unwind(AssertUnwindSafe(|| {
            apply_container(&c, dovi, out);
            // As in the normal E_DATA path: keep the record's NAL length size so bale_codecpar_keyframe splits
            // later packets correctly.
            if matches!(c.codec, CODEC_H264 | CODEC_HEVC) {
                out.nal_length_size = nal_length_size(c.codec, extradata);
                out.valid |= VP_NAL_LENGTH_SIZE;
            }
        }));
        E_DATA
    })
}

/// Per keyframe: re-derives the SPS fields when the packet's SPSs differ from the last ones. See
/// `include/bale_codecpar.h`.
///
/// # Safety
/// `params` must be null or valid and writable for its `struct_size` (at least the ABI 1 size). When `size > 0`,
/// `packet` must point to `size` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_codecpar_keyframe(
    packet: *const u8,
    size: u64,
    params: *mut BaleVideoParams,
) -> i32 {
    if params.is_null() {
        return E_ARG;
    }
    // SAFETY: checked non-null; the caller guarantees it is valid for its struct_size.
    if unsafe { (*params).struct_size } < PARAMS_SIZE_1 {
        return E_ARG;
    }
    // SAFETY: the caller guarantees `packet` covers `size` bytes.
    let Some(packet) = (unsafe { input(packet, size, MAX_PACKET) }) else {
        return E_ARG;
    };
    // SAFETY: valid and writable for the ABI 1 size (checked above).
    let params = unsafe { &mut *params };
    // Work on a copy so a panic or a failed parse leaves *params untouched.
    let mut copy = *params;
    match catch_unwind(AssertUnwindSafe(|| keyframe(packet, &mut copy))) {
        Ok(CHANGED) => {
            *params = copy;
            CHANGED
        }
        Ok(code) => code,
        Err(_) => E_DATA,
    }
}

#[cfg(test)]
mod tests;
