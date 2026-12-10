//! Unit tests over tiny self-made clips (`tests/data/codecpar/`, 64x64 testsrc2 made with ffmpeg/x264/x265/
//! SVT-AV1/libvpx/mpeg2video; `gen.sh` there) and byte-built records, through the C exports.

use super::*;

thread_local! {
    /// Makes `video` panic before its codec parser runs (the export's panic fallback test).
    pub static FORCE_PANIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

const H264_HIGH: &[u8] = include_bytes!("../../tests/data/codecpar/h264_high.h264");
const H264_IL: &[u8] = include_bytes!("../../tests/data/codecpar/h264_il_tff.h264");
const H264_BASE: &[u8] = include_bytes!("../../tests/data/codecpar/h264_base_128x96.h264");
const HEVC_HDR: &[u8] = include_bytes!("../../tests/data/codecpar/hevc_main10_hdr.hevc");
const AV1_HDR: &[u8] = include_bytes!("../../tests/data/codecpar/av1_hdr.obu");
const VP9_IVF: &[u8] = include_bytes!("../../tests/data/codecpar/vp9_p2.ivf");
const MPEG2_IL: &[u8] = include_bytes!("../../tests/data/codecpar/mpeg2_il.m2v");

fn container(codec: u32) -> BaleContainerVideo {
    BaleContainerVideo {
        codec,
        ..BaleContainerVideo::default()
    }
}

fn call(c: &BaleContainerVideo, extradata: &[u8], frame: &[u8]) -> (i32, BaleVideoParams) {
    let mut out = BaleVideoParams::default();
    // SAFETY: slices and structs are live for the call.
    let code = unsafe {
        bale_codecpar_video(
            c,
            extradata.as_ptr(),
            extradata.len() as u64,
            frame.as_ptr(),
            frame.len() as u64,
            &mut out,
        )
    };
    (code, out)
}

fn kf(packet: &[u8], params: &mut BaleVideoParams) -> i32 {
    // SAFETY: as above.
    unsafe { bale_codecpar_keyframe(packet.as_ptr(), packet.len() as u64, params) }
}

/// The first frame of an IVF file.
fn ivf_frame(d: &[u8]) -> &[u8] {
    let size = u32::from_le_bytes([d[32], d[33], d[34], d[35]]) as usize;
    &d[44..44 + size]
}

/// Annex B -> (avcC record, 4-byte length-prefixed access unit without SPS/PPS).
fn to_avcc(annexb: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let units = nal::annexb(annexb);
    let sps: Vec<&[u8]> = units.iter().copied().filter(|n| n[0] & 0x1F == 7).collect();
    let pps: Vec<&[u8]> = units.iter().copied().filter(|n| n[0] & 0x1F == 8).collect();
    let mut rec = vec![
        1,
        sps[0][1],
        sps[0][2],
        sps[0][3],
        0xFF,
        0xE0 | sps.len() as u8,
    ];
    for s in &sps {
        rec.extend_from_slice(&(s.len() as u16).to_be_bytes());
        rec.extend_from_slice(s);
    }
    rec.push(pps.len() as u8);
    for p in &pps {
        rec.extend_from_slice(&(p.len() as u16).to_be_bytes());
        rec.extend_from_slice(p);
    }
    let mut frame = Vec::new();
    for n in units.iter().filter(|n| !matches!(n[0] & 0x1F, 7 | 8)) {
        frame.extend_from_slice(&(n.len() as u32).to_be_bytes());
        frame.extend_from_slice(n);
    }
    (rec, frame)
}

fn annexb_join(units: &[&[u8]]) -> Vec<u8> {
    units
        .iter()
        .flat_map(|n| [&[0u8, 0, 0, 1][..], n].concat())
        .collect()
}

#[test]
fn abi_version() {
    assert_eq!(bale_codecpar_abi_version(), 1);
}

#[test]
fn h264_annexb_and_avcc() {
    let (code, v) = call(&container(CODEC_H264), &[], H264_HIGH);
    assert_eq!(code, OK);
    assert_eq!(v.codec, CODEC_H264);
    assert_eq!(v.profile, 100);
    assert!(v.level > 0 && v.valid & VP_LEVEL != 0);
    assert_eq!(
        (v.width, v.height, v.coded_width, v.coded_height),
        (64, 64, 64, 64)
    );
    assert_eq!((v.bit_depth, v.chroma_format), (8, 1));
    // x264 wrote only the matrix (ffprobe: primaries/transfer unknown, matrix bt709, tv).
    assert_eq!((v.primaries, v.transfer, v.matrix, v.range), (2, 2, 1, 1));
    assert_eq!(
        (v.bitstream_primaries, v.bitstream_matrix, v.bitstream_range),
        (2, 1, 1)
    );
    assert_eq!(v.valid & VP_BITSTREAM_COLOUR, VP_BITSTREAM_COLOUR);
    assert_eq!(v.chroma_location, CHROMA_LOC_CENTER); // x264 chromaloc=1
    assert_eq!(v.field_order, FIELD_PROGRESSIVE);
    assert_eq!(v.nal_length_size, 0);
    assert!(v.dpb_size >= 2 && v.valid & VP_DPB != 0);
    assert!(v.valid & VP_REORDER != 0);
    assert_ne!(v.parameter_set_hash, 0);
    assert_eq!(v.container_fields, 0);
    assert_eq!(v.full_range_pix_fmt, 0);

    let (rec, frame) = to_avcc(H264_HIGH);
    let (code, w) = call(&container(CODEC_H264), &rec, &frame);
    assert_eq!(code, OK);
    assert_eq!(w.nal_length_size, 4);
    assert_eq!(
        (w.profile, w.level, w.width, w.dpb_size),
        (v.profile, v.level, v.width, v.dpb_size)
    );
    assert_eq!(w.parameter_set_hash, v.parameter_set_hash);
}

#[test]
fn h264_interlaced_field_order() {
    let (code, v) = call(&container(CODEC_H264), &[], H264_IL);
    assert_eq!(code, OK);
    assert_eq!(v.interlaced_coding, 1);
    assert_eq!(v.field_order, FIELD_TT);
    assert_eq!(v.coded_height, 64);
    // FlagInterlaced 1 + FieldOrder 6 wins; FieldOrder alone is ignored (as FFmpeg).
    let mut c = container(CODEC_H264);
    c.field_order = 6;
    assert_eq!(call(&c, &[], H264_IL).1.field_order, FIELD_TT);
    c.flag_interlaced = 1;
    let v = call(&c, &[], H264_IL).1;
    assert_eq!(v.field_order, FIELD_BB);
    assert_ne!(v.container_fields & CF_FIELD_ORDER, 0);
}

#[test]
fn h264_constrained_baseline() {
    let v = call(&container(CODEC_H264), &[], H264_BASE).1;
    assert_eq!(v.profile, 66 | PROFILE_H264_CONSTRAINED);
    assert_eq!((v.width, v.height), (128, 96));
}

#[test]
fn hevc_hdr10_sei() {
    let (code, v) = call(&container(CODEC_HEVC), &[], HEVC_HDR);
    assert_eq!(code, OK);
    assert_eq!((v.profile, v.bit_depth, v.chroma_format), (2, 10, 1));
    assert_eq!((v.width, v.height), (64, 64));
    // x265 wrote the matrix only here (ffprobe agrees).
    assert_eq!((v.primaries, v.transfer, v.matrix), (2, 2, 9));
    assert_eq!(v.chroma_location, CHROMA_LOC_LEFT);
    assert!(v.dpb_size > 0);
    // Stream-level HDR is the container's only; the SEI lands in first_frame_*.
    assert_eq!((v.has_mastering, v.has_cll), (0, 0));
    assert_eq!((v.first_frame_has_mastering, v.first_frame_has_cll), (1, 1));
    assert_eq!(
        v.first_frame_mastering_primaries,
        [34000, 16000, 13250, 34500, 7500, 3000, 15635, 16450]
    );
    assert_eq!(
        (v.first_frame_mastering_max, v.first_frame_mastering_min),
        (10_000_000, 50)
    );
    assert_eq!((v.first_frame_max_cll, v.first_frame_max_fall), (1000, 400));
}

#[test]
fn av1_sequence_header_and_metadata() {
    let (code, v) = call(&container(CODEC_AV1), &[], AV1_HDR);
    assert_eq!(code, OK);
    assert_eq!((v.profile, v.bit_depth, v.chroma_format), (0, 10, 1));
    assert_eq!((v.width, v.height), (64, 64));
    assert_eq!((v.primaries, v.transfer, v.matrix, v.range), (9, 16, 9, 1));
    assert_eq!(v.chroma_location, CHROMA_LOC_LEFT);
    assert!(v.valid & VP_FILM_GRAIN != 0);
    assert_eq!(v.first_frame_has_cll, 1);
    assert_eq!((v.first_frame_max_cll, v.first_frame_max_fall), (1000, 400));
    assert_eq!(v.first_frame_has_mastering, 1);
    // 0.708 in 0.16 fixed point -> 0.00002 units, within rounding.
    assert!((i32::from(v.first_frame_mastering_primaries[0]) - 35400).abs() <= 2);
    assert_eq!(v.first_frame_mastering_max, 10_000_000);
    assert!((i64::from(v.first_frame_mastering_min) - 50).abs() <= 1);
    // The same sequence header from an av1C record (marker, 3 more bytes, configOBUs).
    let seq: Vec<u8> = {
        let mut p = 0;
        let mut found = Vec::new();
        while p < AV1_HDR.len() {
            let h = AV1_HDR[p];
            let mut q = p + 1;
            let size = nal::leb128(AV1_HDR, &mut q).unwrap() as usize;
            if (h >> 3) & 15 == 1 {
                found = AV1_HDR[p..q + size].to_vec();
                break;
            }
            p = q + size;
        }
        found
    };
    let av1c = [&[0x81u8, 0, 0, 0][..], &seq].concat();
    let w = call(&container(CODEC_AV1), &av1c, &[]).1;
    assert_eq!((w.width, w.bit_depth, w.primaries), (64, 10, 9));
}

#[test]
fn vp9_keyframe() {
    let (code, v) = call(&container(CODEC_VP9), &[], ivf_frame(VP9_IVF));
    assert_eq!(code, OK);
    assert_eq!((v.profile, v.bit_depth, v.width, v.height), (2, 10, 64, 64));
    assert_eq!((v.dpb_size, v.reorder_frames), (9, 0));
    assert_eq!(v.chroma_location, CHROMA_LOC_UNSPECIFIED);
    assert_eq!(v.level, LEVEL_UNKNOWN);
    // vpcC: level, primaries, transfer.
    let vpcc = [1, 0, 0, 0, 2, 31, 0x82, 9, 16, 9, 0, 0];
    let w = call(&container(CODEC_VP9), &vpcc, ivf_frame(VP9_IVF)).1;
    assert_eq!((w.level, w.primaries, w.transfer), (31, 9, 16));
    // An inter frame first: E_DATA.
    let mut inter = ivf_frame(VP9_IVF).to_vec();
    inter[0] |= 0x04; // frame_type 1 (profile 2: bits 10 0 1 -> frame_type follows show_existing)
    assert_eq!(call(&container(CODEC_VP9), &[], &inter).0, E_DATA);
}

#[test]
fn mpeg2_sequence_headers() {
    let (code, v) = call(&container(CODEC_MPEG2), &[], MPEG2_IL);
    assert_eq!(code, OK);
    assert_eq!((v.profile, v.width, v.height, v.bit_depth), (4, 64, 64, 8));
    assert_eq!((v.sar_num, v.sar_den), (16, 9));
    assert_eq!(v.interlaced_coding, 1);
    assert_eq!(v.field_order, FIELD_TT);
    assert_eq!((v.primaries, v.matrix), (2, 1));
    assert_eq!(v.chroma_location, CHROMA_LOC_LEFT);
    assert_eq!((v.frame_rate_num, v.frame_rate_den), (24, 1));
}

#[test]
fn container_wins_where_stated() {
    let mut c = container(CODEC_H264);
    (c.primaries, c.transfer, c.matrix, c.range) = (9, 16, 2, 2);
    (c.chroma_siting_h, c.chroma_siting_v) = (2, 2);
    (c.sar_num, c.sar_den) = (8, 6);
    (c.frame_rate_num, c.frame_rate_den) = (48000, 2002);
    c.has_mastering = 1;
    c.mastering_primaries = [1, 2, 3, 4, 5, 6, 7, 8];
    (c.mastering_max, c.mastering_min) = (10_000_000, 50);
    c.has_cll = 1;
    (c.max_cll, c.max_fall) = (1000, 400);
    let v = call(&c, &[], H264_HIGH).1;
    // Matrix stated as 2 (unspecified) counts as not stated: the bitstream's 1.
    assert_eq!((v.primaries, v.transfer, v.matrix, v.range), (9, 16, 1, 2));
    assert_eq!((v.bitstream_primaries, v.bitstream_range), (2, 1));
    assert_eq!(v.chroma_location, CHROMA_LOC_CENTER);
    assert_eq!((v.sar_num, v.sar_den), (4, 3));
    assert_eq!((v.frame_rate_num, v.frame_rate_den), (24000, 1001));
    assert_eq!(
        v.container_fields,
        CF_PRIMARIES | CF_TRANSFER | CF_RANGE | CF_CHROMA_LOCATION | CF_SAR | CF_FRAME_RATE
    );
    assert_eq!(
        (v.has_mastering, v.mastering_primaries[7], v.max_cll),
        (1, 8, 1000)
    );
    assert!(v.valid & (VP_MASTERING | VP_CLL) == VP_MASTERING | VP_CLL);
}

/// Hand-built dvcC records (Dolby Vision ISO-BMFF layout), one per profile Bale meets.
#[test]
fn dolby_vision_records() {
    for (p, l, rpu, el, bl, id) in [
        (5, 6, 1, 0, 1, 0),
        (7, 6, 1, 1, 1, 6),
        (8, 9, 1, 0, 1, 1),
        (8, 13, 1, 0, 1, 4),
        (10, 9, 1, 0, 1, 2),
    ] {
        let mut rec = vec![
            1u8,
            0,
            (p << 1) | (l >> 5),
            ((l & 31) << 3) | (rpu << 2) | (el << 1) | bl,
            id << 4,
        ];
        rec.resize(24, 0);
        let mut c = container(CODEC_HEVC);
        c.dovi_record = rec.as_ptr();
        c.dovi_record_size = rec.len() as u64;
        let v = call(&c, &[], HEVC_HDR).1;
        assert_eq!(v.valid & VP_DOVI, VP_DOVI);
        assert_eq!(
            (
                v.dv_version_major,
                v.dv_profile,
                v.dv_level,
                v.dv_rpu_present,
                v.dv_el_present,
                v.dv_bl_present
            ),
            (1, p, l, rpu, el, bl)
        );
        assert_eq!(v.dv_bl_compat_id, id);
    }
    // Short record: none.
    let rec = [1u8, 0, 10, 0x35];
    let mut c = container(CODEC_HEVC);
    c.dovi_record = rec.as_ptr();
    c.dovi_record_size = 4;
    assert_eq!(call(&c, &[], HEVC_HDR).1.has_dovi, 0);
}

#[test]
fn argument_errors() {
    let c = container(CODEC_H264);
    let mut out = BaleVideoParams::default();
    // SAFETY: null and short-size cases are refused before any read beyond struct_size.
    unsafe {
        assert_eq!(
            bale_codecpar_video(
                core::ptr::null(),
                core::ptr::null(),
                0,
                core::ptr::null(),
                0,
                &mut out
            ),
            E_ARG
        );
        assert_eq!(
            bale_codecpar_video(
                &c,
                core::ptr::null(),
                0,
                core::ptr::null(),
                0,
                core::ptr::null_mut()
            ),
            E_ARG
        );
        assert_eq!(
            bale_codecpar_video(&c, core::ptr::null(), 5, core::ptr::null(), 0, &mut out),
            E_ARG
        );
        assert_eq!(
            bale_codecpar_video(
                &c,
                core::ptr::null(),
                MAX_EXTRADATA + 1,
                core::ptr::null(),
                0,
                &mut out
            ),
            E_ARG
        );
        assert_eq!(
            bale_codecpar_keyframe(core::ptr::null(), 0, core::ptr::null_mut()),
            E_ARG
        );
        assert_eq!(
            bale_codecpar_keyframe(core::ptr::null(), 3, &mut out),
            E_ARG
        );
    }
    for codec in [0, 10, 99] {
        assert_eq!(call(&container(codec), &[], H264_HIGH).0, E_ARG);
    }
    let small = BaleContainerVideo {
        struct_size: 100,
        ..container(CODEC_H264)
    };
    assert_eq!(call(&small, &[], H264_HIGH).0, E_ARG);
    let mut out = BaleVideoParams {
        struct_size: 128,
        ..BaleVideoParams::default()
    };
    // SAFETY: as above.
    let code = unsafe {
        bale_codecpar_video(
            &c,
            H264_HIGH.as_ptr(),
            0,
            H264_HIGH.as_ptr(),
            H264_HIGH.len() as u64,
            &mut out,
        )
    };
    assert_eq!(code, E_ARG);
    assert_eq!(kf(H264_HIGH, &mut out), E_ARG);
    // A larger caller struct is fine and keeps its size.
    let mut big = BaleVideoParams {
        struct_size: 256,
        ..BaleVideoParams::default()
    };
    // SAFETY: as above.
    let code = unsafe {
        bale_codecpar_video(
            &c,
            H264_HIGH.as_ptr(),
            0,
            H264_HIGH.as_ptr(),
            H264_HIGH.len() as u64,
            &mut big,
        )
    };
    assert_eq!((code, big.struct_size), (OK, 256));
}

#[test]
fn data_errors_keep_container_fields() {
    let mut c = container(CODEC_H264);
    c.primaries = 9;
    for frame in [&[][..], &[0, 0, 1, 0x65, 0x88, 0x80][..], &H264_HIGH[..12]] {
        let (code, v) = call(&c, &[], frame);
        assert_eq!(code, E_DATA);
        assert_eq!(
            (v.codec, v.primaries, v.parameter_set_hash),
            (CODEC_H264, 9, 0)
        );
        assert_eq!(v.valid & (VP_PROFILE | VP_SIZE), 0);
        assert_eq!(v.valid & VP_COLOUR, VP_COLOUR);
    }
    assert_eq!(call(&container(CODEC_HEVC), &[], &[]).0, E_DATA);
    assert_eq!(call(&container(CODEC_AV1), &[], &[0x12, 0]).0, E_DATA);
    assert_eq!(call(&container(CODEC_VP9), &[], &[]).0, E_DATA);
    assert_eq!(call(&container(CODEC_MPEG2), &[], &[0, 0, 1, 0]).0, E_DATA);
}

#[test]
fn unsupported_codings() {
    for codec in [CODEC_VP8, CODEC_VC1, CODEC_WMV3, CODEC_MPEG4] {
        let mut c = container(codec);
        (c.frame_rate_num, c.frame_rate_den) = (25, 1);
        let (code, v) = call(&c, &[1, 2, 3], &[4, 5, 6]);
        assert_eq!(code, E_UNSUPPORTED);
        assert_eq!((v.codec, v.frame_rate_num), (codec, 25));
    }
    // H.264 with only a subset SPS (MVC/SVC).
    let subset = annexb_join(&[&[0x6F, 118, 0, 30, 0xFF], &[0x65, 0x88]]);
    assert_eq!(call(&container(CODEC_H264), &[], &subset).0, E_UNSUPPORTED);
    // HEVC general_profile_space 1.
    let units = nal::annexb(HEVC_HDR);
    let patched: Vec<Vec<u8>> = units
        .iter()
        .map(|n| {
            let mut n = n.to_vec();
            if (n[0] >> 1) & 0x3F == 33 {
                n[3] |= 0x40;
            }
            n
        })
        .collect();
    let refs: Vec<&[u8]> = patched.iter().map(Vec::as_slice).collect();
    assert_eq!(
        call(&container(CODEC_HEVC), &[], &annexb_join(&refs)).0,
        E_UNSUPPORTED
    );
    // AV1 reduced still-picture header: seq_profile 0, still_picture 1, reduced 1.
    assert_eq!(
        call(&container(CODEC_AV1), &[], &[0x0A, 1, 0x18]).0,
        E_UNSUPPORTED
    );
}

#[test]
fn keyframe_tracks_sps_changes() {
    let mut c = container(CODEC_H264);
    c.primaries = 9; // stated by the container: kept across changes
    let (code, mut v) = call(&c, &[], H264_HIGH);
    assert_eq!(code, OK);
    let first = v;
    assert_eq!(kf(H264_HIGH, &mut v), SAME);
    assert_eq!(v, first);
    // A packet without SPS.
    let slices: Vec<&[u8]> = nal::annexb(H264_HIGH)
        .into_iter()
        .filter(|n| n[0] & 0x1F == 5)
        .collect();
    assert_eq!(kf(&annexb_join(&slices), &mut v), OK);
    assert_eq!(kf(&[], &mut v), OK);
    // A new SPS: size and profile follow it, the container's primaries stay.
    assert_eq!(kf(H264_BASE, &mut v), CHANGED);
    assert_eq!(
        (v.width, v.height, v.profile),
        (128, 96, 66 | PROFILE_H264_CONSTRAINED)
    );
    assert_eq!(v.primaries, 9);
    assert_ne!(v.parameter_set_hash, first.parameter_set_hash);
    assert_eq!(kf(H264_BASE, &mut v), SAME);
    // A changed SPS that does not parse: E_DATA, params untouched.
    let before = v;
    let broken = annexb_join(&[&[0x67, 100, 0, 30]]);
    assert_eq!(kf(&broken, &mut v), E_DATA);
    assert_eq!(v, before);
    // Length-prefixed packets use params.nal_length_size.
    let (rec, frame) = to_avcc(H264_HIGH);
    let mut w = call(&container(CODEC_H264), &rec, &frame).1;
    let (_, base_frame) = to_avcc(H264_BASE);
    let base_units = nal::annexb(H264_BASE);
    let mut base_sps = Vec::new();
    for n in base_units.iter().filter(|n| n[0] & 0x1F == 7) {
        base_sps.extend_from_slice(&(n.len() as u32).to_be_bytes());
        base_sps.extend_from_slice(n);
    }
    base_sps.extend_from_slice(&base_frame);
    assert_eq!(kf(&base_sps, &mut w), CHANGED);
    assert_eq!(w.width, 128);
    // Non-H.264/HEVC codecs: OK, untouched.
    let mut a = call(&container(CODEC_AV1), &[], AV1_HDR).1;
    let before = a;
    assert_eq!(kf(AV1_HDR, &mut a), OK);
    assert_eq!(a, before);
}

#[test]
fn keyframe_after_video_without_parameter_sets() {
    // hev1-style: the record has no arrays and the first packet was not a keyframe.
    let (code, mut v) = call(&container(CODEC_HEVC), &[], &[0, 0, 1, 0x02, 0x01, 0xD0]);
    assert_eq!(code, E_DATA);
    assert_eq!(v.parameter_set_hash, 0);
    assert_eq!(kf(HEVC_HDR, &mut v), CHANGED);
    assert_eq!((v.width, v.bit_depth, v.profile), (64, 10, 2));
    assert!(v.valid & (VP_SIZE | VP_DPB | VP_PROFILE) == VP_SIZE | VP_DPB | VP_PROFILE);
    assert_eq!(kf(HEVC_HDR, &mut v), SAME);
}

/// Seeded mutations of every clip: byte flips, truncations and insertions must never panic (the inner functions
/// are called without the exports' catch_unwind) and must return a defined code.
#[test]
fn mutations_never_panic() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let vp9 = ivf_frame(VP9_IVF);
    let (avcc, avcc_frame) = to_avcc(H264_HIGH);
    let clips: [(u32, &[u8], &[u8]); 7] = [
        (CODEC_H264, &[], H264_HIGH),
        (CODEC_H264, &avcc, &avcc_frame),
        (CODEC_H264, &[], H264_IL),
        (CODEC_HEVC, &[], HEVC_HDR),
        (CODEC_AV1, &[], AV1_HDR),
        (CODEC_VP9, &[], vp9),
        (CODEC_MPEG2, &[], MPEG2_IL),
    ];
    for i in 0..3000 {
        let (codec, extradata, frame) = clips[i % clips.len()];
        let mut ex = extradata.to_vec();
        let mut fr = frame[..frame.len().min(4096)].to_vec();
        for _ in 0..1 + next() % 8 {
            let target = if !ex.is_empty() && next() % 3 == 0 {
                &mut ex
            } else {
                &mut fr
            };
            if target.is_empty() {
                continue;
            }
            let at = (next() as usize) % target.len();
            match next() % 4 {
                0 => target.truncate(at),
                1 => target.insert(at, next() as u8),
                _ => target[at] ^= 1 << (next() % 8),
            }
        }
        let mut out = BaleVideoParams::default();
        let code = video(&container(codec), &[], &ex, &fr, &mut out);
        assert!(matches!(code, OK | E_DATA | E_UNSUPPORTED), "{code}");
        let code = keyframe(&fr, &mut out);
        assert!(matches!(code, OK | SAME | CHANGED | E_DATA), "{code}");
    }
}

/// MSB-first bit writer for hand-built parameter sets.
#[derive(Default)]
struct BitWriter {
    bits: Vec<bool>,
}

impl BitWriter {
    fn put(&mut self, v: u64, n: u32) -> &mut Self {
        for i in (0..n).rev() {
            self.bits.push((v >> i) & 1 == 1);
        }
        self
    }

    fn ue(&mut self, v: u64) -> &mut Self {
        let x = u128::from(v) + 1;
        let n = 128 - x.leading_zeros();
        for _ in 1..n {
            self.bits.push(false);
        }
        for i in (0..n).rev() {
            self.bits.push((x >> i) & 1 == 1);
        }
        self
    }

    /// RBSP with trailing bits, emulation prevention applied.
    fn escaped(&self) -> Vec<u8> {
        let mut bits = self.bits.clone();
        bits.push(true);
        while !bits.len().is_multiple_of(8) {
            bits.push(false);
        }
        let rbsp: Vec<u8> = bits
            .chunks(8)
            .map(|c| c.iter().fold(0u8, |a, b| (a << 1) | u8::from(*b)))
            .collect();
        let mut out = Vec::new();
        let mut zeros = 0;
        for b in rbsp {
            if zeros >= 2 && b <= 3 {
                out.push(3);
                zeros = 0;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            out.push(b);
        }
        out
    }
}

/// An HEVC Main 4:2:0 64x64 SPS NAL unit (header included) with the given conformance window offsets.
fn hevc_sps(left: u64, right: u64, top: u64, bottom: u64) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.put(0, 4).put(0, 3).put(1, 1); // vps id, max_sub_layers_minus1, temporal_id_nesting
    w.put(0, 2).put(0, 1).put(1, 5).put(0x6000_0000, 32); // profile space/tier/idc, compatibility
    w.put(0b1001, 4).put(0, 43).put(0, 1).put(93, 8); // source flags, reserved, inbld, level_idc
    w.ue(0).ue(1).ue(64).ue(64); // sps id, chroma_format_idc, width, height
    w.put(1, 1).ue(left).ue(right).ue(top).ue(bottom); // conformance window
    w.ue(0).ue(0).ue(4); // bit depths, log2_max_pic_order_cnt_lsb_minus4
    w.put(1, 1).ue(4).ue(0).ue(0); // sub_layer_ordering_info
    w.ue(0).ue(1).ue(0).ue(1).ue(0).ue(0); // CB 8..16, TB 4..8, hierarchy depths
    w.put(0, 1).put(0, 1).put(0, 1).put(0, 1); // scaling list, amp, sao, pcm
    w.ue(0).put(0, 1).put(0, 1).put(0, 1); // short-term RPS, long-term, temporal MVP, strong intra
    w.put(0, 1).put(0, 1); // vui, extension
    [&[0x42u8, 0x01][..], &w.escaped()].concat()
}

#[test]
fn hevc_conformance_window_is_checked() {
    let ok = annexb_join(&[&hevc_sps(0, 0, 0, 0)]);
    let (code, v) = call(&container(CODEC_HEVC), &[], &ok);
    assert_eq!(code, OK);
    assert_eq!((v.width, v.height, v.coded_width), (64, 64, 64));
    let cropped = annexb_join(&[&hevc_sps(1, 2, 3, 4)]);
    let v = call(&container(CODEC_HEVC), &[], &cropped).1;
    assert_eq!((v.width, v.height), (58, 50));
    // A window as wide as the picture, and one whose SubWidthC product wraps a u64 to 0.
    for sps in [
        hevc_sps(16, 16, 0, 0),
        hevc_sps(0, 0, 0, 32),
        hevc_sps(1 << 63, 0, 0, 0),
    ] {
        let (code, v) = call(&container(CODEC_HEVC), &[], &annexb_join(&[&sps]));
        assert_eq!(code, E_DATA);
        assert_eq!(v.valid & VP_SIZE, 0);
    }
}

#[test]
fn panic_fallback_keeps_nal_length_size() {
    let (rec, frame) = to_avcc(H264_HIGH);
    FORCE_PANIC.with(|f| f.set(true));
    let (code, mut v) = call(&container(CODEC_H264), &rec, &frame);
    FORCE_PANIC.with(|f| f.set(false));
    assert_eq!(code, E_DATA);
    assert_eq!((v.codec, v.nal_length_size), (CODEC_H264, 4));
    assert_eq!(v.valid & VP_NAL_LENGTH_SIZE, VP_NAL_LENGTH_SIZE);
    assert_eq!(v.valid & VP_FIRST_FRAME_HDR, 0);
    // The next keyframe with an in-band SPS (length-prefixed) fills the bitstream fields.
    let mut packet = Vec::new();
    for n in nal::annexb(H264_HIGH).iter().filter(|n| n[0] & 0x1F == 7) {
        packet.extend_from_slice(&(n.len() as u32).to_be_bytes());
        packet.extend_from_slice(n);
    }
    packet.extend_from_slice(&frame);
    assert_eq!(kf(&packet, &mut v), CHANGED);
    assert_eq!((v.width, v.profile), (64, 100));
}

#[test]
fn first_frame_hdr_only_after_a_scan() {
    assert_eq!(
        call(&container(CODEC_HEVC), &[], HEVC_HDR).1.valid & VP_FIRST_FRAME_HDR,
        VP_FIRST_FRAME_HDR
    );
    let (code, v) = call(&container(CODEC_HEVC), &[], &[0, 0, 1, 0x02, 0x01, 0xD0]);
    assert_eq!((code, v.valid & VP_FIRST_FRAME_HDR), (E_DATA, 0));
    assert_eq!(
        call(&container(CODEC_HEVC), &[], &[]).1.valid & VP_FIRST_FRAME_HDR,
        0
    );
}

#[test]
fn oversized_sps_units_are_skipped() {
    let mut junk = vec![0x67u8];
    junk.resize(nal::MAX_SMALL_NAL + 1, 0x5A);
    // In front of the real SPS: the real one is parsed, and the hash is the plain stream's.
    let plain = call(&container(CODEC_H264), &[], H264_HIGH).1;
    let mixed = [annexb_join(&[&junk]), H264_HIGH.to_vec()].concat();
    let (code, mut v) = call(&container(CODEC_H264), &[], &mixed);
    assert_eq!(code, OK);
    assert_eq!(
        (v.width, v.parameter_set_hash),
        (64, plain.parameter_set_hash)
    );
    assert_eq!(kf(&mixed, &mut v), SAME);
    // Alone: no SPS at all (OK every time, never E_DATA).
    let only = annexb_join(&[&junk]);
    assert_eq!(kf(&only, &mut v), OK);
    assert_eq!(kf(&only, &mut v), OK);
    assert_eq!(call(&container(CODEC_H264), &[], &only).0, E_DATA);
    // HEVC likewise.
    let mut junk = vec![0x42u8, 0x01];
    junk.resize(nal::MAX_SMALL_NAL + 1, 0x5A);
    let plain = call(&container(CODEC_HEVC), &[], HEVC_HDR).1;
    let mixed = [annexb_join(&[&junk]), HEVC_HDR.to_vec()].concat();
    let (code, mut v) = call(&container(CODEC_HEVC), &[], &mixed);
    assert_eq!((code, v.parameter_set_hash), (OK, plain.parameter_set_hash));
    assert_eq!(kf(&annexb_join(&[&junk]), &mut v), OK);
}
