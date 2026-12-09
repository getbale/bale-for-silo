//! Compile the public audio converter header as C and C++, checking it against Rust's actual
//! layout, constants and signatures (the FFmpegInteropX fork includes it). Linux CI has cc/c++.
#![cfg(not(windows))]
use bale_gpu::swr::*;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_swr.h\"\n");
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
        BaleSwrParams,
        struct_size,
        in_format,
        in_planar,
        in_channels,
        in_channel_mask,
        in_rate,
        out_format,
        out_channel_mask,
        out_rate,
        flags
    );
    // Function pointer assignments check every export's C declaration.
    source.push_str(
        "static uint32_t (*abi_version)(void) = &bale_swr_abi_version;\n\
         static int32_t (*create_ctx)(const BaleSwrParams*, void**) = &bale_swr_create;\n\
         static int32_t (*convert_pcm)(void*, const uint8_t* const*, uint32_t, uint8_t*, uint32_t, uint32_t*) = &bale_swr_convert;\n\
         static uint32_t (*out_max)(void*, uint32_t) = &bale_swr_out_frames_max;\n\
         static int32_t (*flush_ctx)(void*, uint8_t*, uint32_t, uint32_t*) = &bale_swr_flush;\n\
         static uint64_t (*buffered)(void*) = &bale_swr_buffered_out_frames;\n\
         static void (*reset_ctx)(void*) = &bale_swr_reset;\n\
         static void (*destroy_ctx)(void*) = &bale_swr_destroy;\n",
    );
    for (name, value) in [
        ("BALE_SWR_OK", OK),
        ("BALE_SWR_E_ARG", E_ARG),
        ("BALE_SWR_E_UNSUPPORTED", E_UNSUPPORTED),
        ("BALE_SWR_E_MEMORY", E_MEMORY),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }
    for (name, value) in [
        ("BALE_SWR_U8", FMT_U8),
        ("BALE_SWR_S16", FMT_S16),
        ("BALE_SWR_S32", FMT_S32),
        ("BALE_SWR_FLT", FMT_FLT),
        ("BALE_SWR_DBL", FMT_DBL),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }

    let dir = std::env::temp_dir().join(format!("bale-swr-header-{}", std::process::id()));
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
