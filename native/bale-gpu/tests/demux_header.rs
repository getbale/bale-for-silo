//! Compile the public demux header as C11 and C++, checking sizeof, alignof and every field offset against
//! Rust's layout, every export's declaration and the constants (the FFmpegInteropX fork includes it).
#![cfg(not(windows))]
use bale_gpu::demux::audio_params::*;
use bale_gpu::demux::demuxer::*;
use bale_gpu::demux::ffi::*;
use bale_gpu::demux::io::{Error, PADDING};
use bale_gpu::demux::mkv::codec;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_demux.h\"\n");
    macro_rules! record {
        ($ty:ty, $size:expr, $($field:ident),+ $(,)?) => {{
            assert_eq!(size_of::<$ty>(), $size as usize, stringify!($ty));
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
        BaleDemuxIo,
        IO_SIZE_1,
        struct_size,
        flags,
        size,
        opaque,
        read_at,
        aborted,
        reserved
    );
    record!(BaleDemuxAlloc, 24, opaque, alloc, release);
    record!(
        BaleDemuxConfig,
        CONFIG_SIZE_1,
        struct_size,
        flags,
        max_packet_bytes,
        max_header_bytes,
        max_index_entries,
        read_chunk,
        reserved
    );
    record!(
        BaleDemuxFormat,
        FORMAT_SIZE_1,
        struct_size,
        format,
        name,
        nb_tracks,
        nb_chapters,
        start_time,
        duration,
        bit_rate,
        title,
        flags,
        reserved
    );
    record!(
        BaleDemuxTrack,
        TRACK_SIZE_1,
        struct_size,
        index,
        kind,
        codec,
        codec_name,
        time_base_num,
        time_base_den,
        start_time,
        duration,
        disposition,
        language,
        title,
        extradata,
        extradata_size,
        codec_tag,
        bit_rate,
        sample_rate,
        channels,
        channel_mask,
        bits_per_coded_sample,
        block_align,
        frame_size,
        initial_padding,
        trailing_padding,
        seek_preroll,
        width,
        height,
        rotation,
        flags,
        file_name,
        mime_type,
        attachment_size,
        reserved
    );
    record!(
        BaleDemuxAudioParams,
        AUDIO_PARAMS_SIZE_1,
        struct_size,
        valid,
        codec,
        profile,
        sample_rate,
        channels,
        channel_mask,
        bits_per_raw_sample,
        bits_per_coded_sample,
        bit_rate,
        frame_size,
        reserved
    );
    record!(
        BaleDemuxChapter,
        CHAPTER_SIZE_1,
        struct_size,
        reserved0,
        start_ns,
        end_ns,
        uid,
        title,
        reserved
    );
    record!(
        BaleDemuxPacket,
        PACKET_SIZE_1,
        struct_size,
        track,
        pts,
        dts,
        duration,
        pos,
        data,
        buffer,
        size,
        flags,
        skip_samples,
        discard_padding,
        reserved0,
        new_extradata,
        new_extradata_size,
        block_additional,
        block_additional_size,
        block_add_id,
        reserved
    );
    record!(
        BaleDemuxStats,
        STATS_SIZE_1,
        struct_size,
        resyncs,
        read_calls,
        read_bytes,
        direct_bytes,
        seeks,
        dropped,
        reserved
    );
    // Function pointer assignments check every export's C declaration.
    source.push_str(
        "static uint32_t (*f_abi)(void) = &bale_demux_abi_version;\n\
         static uint32_t (*f_probe)(const uint8_t*, uint64_t, uint64_t) = &bale_demux_probe;\n\
         static int32_t (*f_open)(const BaleDemuxIo*, const BaleDemuxAlloc*, const BaleDemuxConfig*, uint32_t, \
         void**) = &bale_demux_open;\n\
         static int32_t (*f_format)(void*, BaleDemuxFormat*) = &bale_demux_format;\n\
         static int32_t (*f_track)(void*, uint32_t, BaleDemuxTrack*) = &bale_demux_track;\n\
         static int32_t (*f_chapter)(void*, uint32_t, BaleDemuxChapter*) = &bale_demux_chapter;\n\
         static int32_t (*f_cv)(void*, uint32_t, BaleContainerVideo*) = &bale_demux_container_video;\n\
         static int32_t (*f_vp)(void*, uint32_t, BaleVideoParams*) = &bale_demux_video_params;\n\
         static int32_t (*f_ap)(void*, uint32_t, BaleDemuxAudioParams*) = &bale_demux_audio_params;\n\
         static int32_t (*f_discard)(void*, uint32_t, uint32_t) = &bale_demux_set_discard;\n\
         static int32_t (*f_read)(void*, BaleDemuxPacket*) = &bale_demux_read_packet;\n\
         static int32_t (*f_seek)(void*, int32_t, int64_t, int64_t, int64_t, uint32_t) = &bale_demux_seek;\n\
         static int64_t (*f_att)(void*, uint32_t, uint64_t, uint8_t*, uint64_t) = &bale_demux_read_attachment;\n\
         static void (*f_reset)(void*) = &bale_demux_reset;\n\
         static int32_t (*f_stats)(void*, BaleDemuxStats*) = &bale_demux_stats;\n\
         static void (*f_destroy)(void*) = &bale_demux_destroy;\n",
    );
    let mut consts: Vec<(&str, i64)> = vec![
        ("BALE_DEMUX_OK", OK as i64),
        ("BALE_DEMUX_EOF", Error::Eof.code() as i64),
        ("BALE_DEMUX_E_ARG", Error::Arg.code() as i64),
        ("BALE_DEMUX_E_DATA", Error::Data.code() as i64),
        ("BALE_DEMUX_E_IO", Error::Io.code() as i64),
        ("BALE_DEMUX_E_UNSUPPORTED", Error::Unsupported.code() as i64),
        ("BALE_DEMUX_E_NOMEM", Error::NoMem.code() as i64),
        ("BALE_DEMUX_E_LIMIT", Error::Limit.code() as i64),
        ("BALE_DEMUX_E_SEEK", Error::Seek.code() as i64),
        ("BALE_DEMUX_E_ABORTED", Error::Aborted.code() as i64),
        ("BALE_DEMUX_NOPTS", NOPTS),
        ("BALE_DEMUX_PADDING", PADDING as i64),
        ("BALE_DEMUX_FORMAT_NONE", 0),
        ("BALE_DEMUX_FORMAT_MATROSKA", FORMAT_MATROSKA as i64),
        ("BALE_DEMUX_FORMAT_MP4", FORMAT_MP4 as i64),
        ("BALE_DEMUX_FORMAT_FMP4_STREAM", FORMAT_FMP4_STREAM as i64),
        ("BALE_DEMUX_FORMAT_MPEGTS", FORMAT_MPEGTS as i64),
        ("BALE_DEMUX_KIND_VIDEO", Kind::Video as i64),
        ("BALE_DEMUX_KIND_AUDIO", Kind::Audio as i64),
        ("BALE_DEMUX_KIND_DATA", Kind::Data as i64),
        ("BALE_DEMUX_KIND_SUBTITLE", Kind::Subtitle as i64),
        ("BALE_DEMUX_KIND_ATTACHMENT", Kind::Attachment as i64),
        ("BALE_DEMUX_IO_SEEKABLE", IO_SEEKABLE as i64),
        ("BALE_DEMUX_CFG_EAGER_INDEX", CFG_EAGER_INDEX as i64),
        ("BALE_DEMUX_CFG_WHOLE_PROBE", CFG_WHOLE_PROBE as i64),
        ("BALE_DEMUX_FMT_INDEX", FMT_INDEX as i64),
        ("BALE_DEMUX_FMT_LIVE", FMT_LIVE as i64),
        ("BALE_DEMUX_TRACK_ATTACHED_PIC", TRACK_ATTACHED_PIC as i64),
        ("BALE_DEMUX_TRACK_ENCODED", TRACK_ENCODED as i64),
        ("BALE_DEMUX_PKT_KEY", PKT_KEY as i64),
        ("BALE_DEMUX_PKT_CORRUPT", PKT_CORRUPT as i64),
        ("BALE_DEMUX_PKT_DISCARD", PKT_DISCARD as i64),
        ("BALE_DEMUX_SEEK_ANY", SEEK_ANY as i64),
        ("BALE_DEMUX_IO_SIZE_1", IO_SIZE_1 as i64),
        ("BALE_DEMUX_CONFIG_SIZE_1", CONFIG_SIZE_1 as i64),
        ("BALE_DEMUX_FORMAT_SIZE_1", FORMAT_SIZE_1 as i64),
        ("BALE_DEMUX_TRACK_SIZE_1", TRACK_SIZE_1 as i64),
        ("BALE_DEMUX_AUDIO_PARAMS_SIZE_1", AUDIO_PARAMS_SIZE_1 as i64),
        ("BALE_AP_CODEC", AP_CODEC as i64),
        ("BALE_AP_PROFILE", AP_PROFILE as i64),
        ("BALE_AP_SAMPLE_RATE", AP_SAMPLE_RATE as i64),
        ("BALE_AP_CHANNELS", AP_CHANNELS as i64),
        ("BALE_AP_CHANNEL_MASK", AP_CHANNEL_MASK as i64),
        ("BALE_AP_BITS_PER_RAW_SAMPLE", AP_BITS_PER_RAW_SAMPLE as i64),
        (
            "BALE_AP_BITS_PER_CODED_SAMPLE",
            AP_BITS_PER_CODED_SAMPLE as i64,
        ),
        ("BALE_AP_BIT_RATE", AP_BIT_RATE as i64),
        ("BALE_AP_FRAME_SIZE", AP_FRAME_SIZE as i64),
        ("BALE_DEMUX_CHAPTER_SIZE_1", CHAPTER_SIZE_1 as i64),
        ("BALE_DEMUX_PACKET_SIZE_1", PACKET_SIZE_1 as i64),
        ("BALE_DEMUX_STATS_SIZE_1", STATS_SIZE_1 as i64),
    ];
    consts.extend([
        ("BALE_DEMUX_CODEC_AAC", codec::AAC as i64),
        ("BALE_DEMUX_CODEC_AC3", codec::AC3 as i64),
        ("BALE_DEMUX_CODEC_EAC3", codec::EAC3 as i64),
        ("BALE_DEMUX_CODEC_DTS", codec::DTS as i64),
        ("BALE_DEMUX_CODEC_TRUEHD", codec::TRUEHD as i64),
        ("BALE_DEMUX_CODEC_MP3", codec::MP3 as i64),
        ("BALE_DEMUX_CODEC_MP2", codec::MP2 as i64),
        ("BALE_DEMUX_CODEC_MP1", codec::MP1 as i64),
        ("BALE_DEMUX_CODEC_OPUS", codec::OPUS as i64),
        ("BALE_DEMUX_CODEC_VORBIS", codec::VORBIS as i64),
        ("BALE_DEMUX_CODEC_FLAC", codec::FLAC as i64),
        ("BALE_DEMUX_CODEC_ALAC", codec::ALAC as i64),
        ("BALE_DEMUX_CODEC_PCM_S16LE", codec::PCM_S16LE as i64),
        ("BALE_DEMUX_CODEC_PCM_S16BE", codec::PCM_S16BE as i64),
        ("BALE_DEMUX_CODEC_PCM_S24LE", codec::PCM_S24LE as i64),
        ("BALE_DEMUX_CODEC_PCM_S24BE", codec::PCM_S24BE as i64),
        ("BALE_DEMUX_CODEC_PCM_S32LE", codec::PCM_S32LE as i64),
        ("BALE_DEMUX_CODEC_PCM_S32BE", codec::PCM_S32BE as i64),
        ("BALE_DEMUX_CODEC_PCM_F32LE", codec::PCM_F32LE as i64),
        ("BALE_DEMUX_CODEC_PCM_F64LE", codec::PCM_F64LE as i64),
        ("BALE_DEMUX_CODEC_PCM_U8", codec::PCM_U8 as i64),
        ("BALE_DEMUX_CODEC_SUBRIP", codec::SUBRIP as i64),
        ("BALE_DEMUX_CODEC_ASS", codec::ASS as i64),
        ("BALE_DEMUX_CODEC_WEBVTT", codec::WEBVTT as i64),
        ("BALE_DEMUX_CODEC_DVD_SUBTITLE", codec::DVD_SUBTITLE as i64),
        ("BALE_DEMUX_CODEC_DVB_SUBTITLE", codec::DVB_SUBTITLE as i64),
        ("BALE_DEMUX_CODEC_HDMV_PGS", codec::HDMV_PGS as i64),
        ("BALE_DEMUX_CODEC_MOV_TEXT", codec::MOV_TEXT as i64),
        ("BALE_DEMUX_CODEC_ATTACHMENT", codec::ATTACHMENT as i64),
        ("BALE_DEMUX_CODEC_MJPEG", codec::MJPEG as i64),
        ("BALE_DEMUX_CODEC_PNG", codec::PNG as i64),
    ]);
    for (name, value) in consts {
        // INT64_MIN cannot be written as a literal.
        let v = if value == i64::MIN {
            "(-9223372036854775807LL - 1)".to_string()
        } else {
            format!("({value}LL)")
        };
        source.push_str(&format!("CHECK((long long)({name}) == {v});\n"));
    }

    let dir = std::env::temp_dir().join(format!("bale-demux-header-{}", std::process::id()));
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
            .args([
                standard,
                "-Wall",
                "-Wextra",
                "-Wpadded",
                "-Wno-unused-variable",
                "-Werror",
                "-fsyntax-only",
                "-I",
            ])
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
