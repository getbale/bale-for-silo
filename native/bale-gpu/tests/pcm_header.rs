//! Compile the public PCM decoder header as C and C++, checking it against Rust's actual layout
//! and constants (the FFmpegInteropX fork includes it). Linux CI has cc/c++.
#![cfg(not(windows))]
use bale_gpu::pcm::*;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_pcm.h\"\n");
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
        BalePcmBlock,
        data,
        channel_mask,
        format,
        bits_per_raw_sample,
        channels,
        frames,
        sample_rate,
        bytes,
        reserved
    );
    // Function pointer assignments check every export's C declaration.
    source.push_str(
        "static uint32_t (*abi_version)(void) = &bale_pcm_abi_version;\n\
         static void* (*create_dec)(uint32_t, uint32_t, uint64_t) = &bale_pcm_create;\n\
         static int32_t (*decode_blk)(void*, const uint8_t*, size_t, BalePcmBlock*) = &bale_pcm_decode;\n\
         static void (*reset_dec)(void*) = &bale_pcm_reset;\n\
         static void (*destroy_dec)(void*) = &bale_pcm_destroy;\n",
    );
    for (name, value) in [
        ("BALE_PCM_NO_OUTPUT", i64::from(NO_OUTPUT)),
        ("BALE_PCM_BLOCK", i64::from(BLOCK)),
        ("BALE_PCM_FORMAT_CHANGED", i64::from(FORMAT_CHANGED)),
        ("BALE_PCM_E_ARG", i64::from(E_ARG)),
        ("BALE_PCM_E_DATA", i64::from(E_DATA)),
        ("BALE_PCM_E_FORMAT", i64::from(E_FORMAT)),
        ("BALE_PCM_CODEC_U8", i64::from(CODEC_U8)),
        ("BALE_PCM_CODEC_S8", i64::from(CODEC_S8)),
        ("BALE_PCM_CODEC_S16LE", i64::from(CODEC_S16LE)),
        ("BALE_PCM_CODEC_S16BE", i64::from(CODEC_S16BE)),
        ("BALE_PCM_CODEC_S24LE", i64::from(CODEC_S24LE)),
        ("BALE_PCM_CODEC_S24BE", i64::from(CODEC_S24BE)),
        ("BALE_PCM_CODEC_S32LE", i64::from(CODEC_S32LE)),
        ("BALE_PCM_CODEC_S32BE", i64::from(CODEC_S32BE)),
        ("BALE_PCM_CODEC_F32LE", i64::from(CODEC_F32LE)),
        ("BALE_PCM_CODEC_F32BE", i64::from(CODEC_F32BE)),
        ("BALE_PCM_CODEC_F64LE", i64::from(CODEC_F64LE)),
        ("BALE_PCM_CODEC_F64BE", i64::from(CODEC_F64BE)),
        ("BALE_PCM_CODEC_BLURAY", i64::from(CODEC_BLURAY)),
        ("BALE_PCM_CODEC_DVD", i64::from(CODEC_DVD)),
        ("BALE_PCM_FORMAT_U8", i64::from(FORMAT_U8)),
        ("BALE_PCM_FORMAT_S16", i64::from(FORMAT_S16)),
        ("BALE_PCM_FORMAT_S32", i64::from(FORMAT_S32)),
        ("BALE_PCM_FORMAT_FLT", i64::from(FORMAT_FLT)),
        ("BALE_PCM_FORMAT_DBL", i64::from(FORMAT_DBL)),
        ("BALE_PCM_MAX_CHANNELS", i64::from(MAX_CHANNELS)),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }

    let dir = std::env::temp_dir().join(format!("bale-pcm-header-{}", std::process::id()));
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
