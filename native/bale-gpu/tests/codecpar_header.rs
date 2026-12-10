//! Compile the public codec parameters header as C and C++, checking it against Rust's actual layout and
//! constants (the FFmpegInteropX fork includes it). Linux CI has cc/c++.
#![cfg(not(windows))]
use bale_gpu::codecpar::*;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_codecpar.h\"\n");
    macro_rules! record {
        ($ty:ty, $($field:ident),+ $(,)?) => {{
            source.push_str(&format!(
                "CHECK(sizeof({}) == {});\nCHECK(ALIGN({}) == {});\n",
                stringify!($ty),
                size_of::<$ty>(),
                stringify!($ty),
                align_of::<$ty>()
            ));
            $(source.push_str(&format!(
                "CHECK(offsetof({}, {}) == {});\n",
                stringify!($ty),
                stringify!($field),
                offset_of!($ty, $field)
            ));)+
        }};
    }
    record!(
        BaleContainerVideo,
        struct_size,
        codec,
        width,
        height,
        sar_num,
        sar_den,
        frame_rate_num,
        frame_rate_den,
        primaries,
        transfer,
        matrix,
        range,
        chroma_siting_h,
        chroma_siting_v,
        flag_interlaced,
        field_order,
        has_mastering,
        has_cll,
        reserved0,
        mastering_primaries,
        mastering_max,
        mastering_min,
        max_cll,
        max_fall,
        dovi_record,
        dovi_record_size,
        reserved1
    );
    record!(
        BaleVideoParams,
        struct_size,
        valid,
        profile,
        level,
        width,
        height,
        coded_width,
        coded_height,
        sar_num,
        sar_den,
        frame_rate_num,
        frame_rate_den,
        bit_depth,
        chroma_format,
        primaries,
        transfer,
        matrix,
        range,
        bitstream_primaries,
        bitstream_transfer,
        bitstream_matrix,
        bitstream_range,
        chroma_location,
        field_order,
        full_range_pix_fmt,
        nal_length_size,
        dpb_size,
        reorder_frames,
        has_mastering,
        has_cll,
        first_frame_has_mastering,
        first_frame_has_cll,
        mastering_primaries,
        mastering_max,
        mastering_min,
        max_cll,
        max_fall,
        has_dovi,
        dv_version_major,
        dv_version_minor,
        dv_profile,
        dv_level,
        dv_rpu_present,
        dv_el_present,
        dv_bl_present,
        dv_bl_compat_id,
        film_grain,
        level_lenient,
        interlaced_coding,
        codec,
        parameter_set_hash,
        container_fields,
        reserved0,
        first_frame_mastering_primaries,
        first_frame_mastering_max,
        first_frame_mastering_min,
        first_frame_max_cll,
        first_frame_max_fall,
        reserved1
    );
    // Function pointer assignments check every export's C declaration.
    source.push_str(
        "static uint32_t (*abi_version)(void) = &bale_codecpar_abi_version;\n\
         static int32_t (*video)(const BaleContainerVideo*, const uint8_t*, uint64_t, const uint8_t*, uint64_t, \
         BaleVideoParams*) = &bale_codecpar_video;\n\
         static int32_t (*keyframe)(const uint8_t*, uint64_t, BaleVideoParams*) = &bale_codecpar_keyframe;\n",
    );
    for (name, value) in [
        ("BALE_CODECPAR_OK", OK as i64),
        ("BALE_CODECPAR_SAME", SAME as i64),
        ("BALE_CODECPAR_CHANGED", CHANGED as i64),
        ("BALE_CODECPAR_E_ARG", E_ARG as i64),
        ("BALE_CODECPAR_E_DATA", E_DATA as i64),
        ("BALE_CODECPAR_E_UNSUPPORTED", E_UNSUPPORTED as i64),
        ("BALE_CODECPAR_MAX_EXTRADATA", MAX_EXTRADATA as i64),
        ("BALE_CODECPAR_MAX_PACKET", MAX_PACKET as i64),
        ("BALE_CODECPAR_MAX_DOVI_RECORD", MAX_DOVI_RECORD as i64),
        ("BALE_CODECPAR_UNSET", UNSET as i64),
        ("BALE_CODECPAR_CONTAINER_SIZE_1", CONTAINER_SIZE_1 as i64),
        ("BALE_CODECPAR_PARAMS_SIZE_1", PARAMS_SIZE_1 as i64),
        ("BALE_CODEC_H264", CODEC_H264 as i64),
        ("BALE_CODEC_HEVC", CODEC_HEVC as i64),
        ("BALE_CODEC_AV1", CODEC_AV1 as i64),
        ("BALE_CODEC_VP9", CODEC_VP9 as i64),
        ("BALE_CODEC_VP8", CODEC_VP8 as i64),
        ("BALE_CODEC_MPEG2", CODEC_MPEG2 as i64),
        ("BALE_CODEC_VC1", CODEC_VC1 as i64),
        ("BALE_CODEC_WMV3", CODEC_WMV3 as i64),
        ("BALE_CODEC_MPEG4", CODEC_MPEG4 as i64),
        ("BALE_PROFILE_UNKNOWN", PROFILE_UNKNOWN as i64),
        (
            "BALE_PROFILE_H264_CONSTRAINED",
            PROFILE_H264_CONSTRAINED as i64,
        ),
        ("BALE_PROFILE_H264_INTRA", PROFILE_H264_INTRA as i64),
        ("BALE_LEVEL_UNKNOWN", LEVEL_UNKNOWN as i64),
        ("BALE_VP_PROFILE", VP_PROFILE as i64),
        ("BALE_VP_LEVEL", VP_LEVEL as i64),
        ("BALE_VP_SIZE", VP_SIZE as i64),
        ("BALE_VP_CODED_SIZE", VP_CODED_SIZE as i64),
        ("BALE_VP_SAR", VP_SAR as i64),
        ("BALE_VP_FRAME_RATE", VP_FRAME_RATE as i64),
        ("BALE_VP_BIT_DEPTH", VP_BIT_DEPTH as i64),
        ("BALE_VP_CHROMA_FORMAT", VP_CHROMA_FORMAT as i64),
        ("BALE_VP_COLOUR", VP_COLOUR as i64),
        ("BALE_VP_BITSTREAM_COLOUR", VP_BITSTREAM_COLOUR as i64),
        ("BALE_VP_CHROMA_LOCATION", VP_CHROMA_LOCATION as i64),
        ("BALE_VP_FIELD_ORDER", VP_FIELD_ORDER as i64),
        ("BALE_VP_NAL_LENGTH_SIZE", VP_NAL_LENGTH_SIZE as i64),
        ("BALE_VP_DPB", VP_DPB as i64),
        ("BALE_VP_REORDER", VP_REORDER as i64),
        ("BALE_VP_MASTERING", VP_MASTERING as i64),
        ("BALE_VP_CLL", VP_CLL as i64),
        ("BALE_VP_DOVI", VP_DOVI as i64),
        ("BALE_VP_FIRST_FRAME_HDR", VP_FIRST_FRAME_HDR as i64),
        ("BALE_VP_FILM_GRAIN", VP_FILM_GRAIN as i64),
        ("BALE_CF_PRIMARIES", CF_PRIMARIES as i64),
        ("BALE_CF_TRANSFER", CF_TRANSFER as i64),
        ("BALE_CF_MATRIX", CF_MATRIX as i64),
        ("BALE_CF_RANGE", CF_RANGE as i64),
        ("BALE_CF_SAR", CF_SAR as i64),
        ("BALE_CF_FRAME_RATE", CF_FRAME_RATE as i64),
        ("BALE_CF_CHROMA_LOCATION", CF_CHROMA_LOCATION as i64),
        ("BALE_CF_FIELD_ORDER", CF_FIELD_ORDER as i64),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }

    let dir = std::env::temp_dir().join(format!("bale-codecpar-header-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (compiler, extension, standard, prefix) in [
        (
            "cc",
            "c",
            "-std=c11",
            "#define CHECK(x) _Static_assert(x, #x)\n#define ALIGN(x) _Alignof(x)\n",
        ),
        (
            "c++",
            "cpp",
            "-std=c++11",
            "#define CHECK(x) static_assert(x, #x)\n#define ALIGN(x) alignof(x)\n",
        ),
    ] {
        let path = dir.join(format!("layout.{extension}"));
        std::fs::write(&path, format!("{prefix}{source}")).unwrap();
        let result = Command::new(compiler)
            .args([standard, "-Werror", "-fsyntax-only", "-I"])
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/include"))
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "header layout ({compiler}): {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
