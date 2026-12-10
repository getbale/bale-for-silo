//! Compile the public Vorbis decoder header as C and C++, checking it against Rust's actual layout
//! and constants (the FFmpegInteropX fork includes it). Linux CI has cc/c++.
#![cfg(not(windows))]
use bale_gpu::vorbis::*;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_vorbis.h\"\n");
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
        BaleVorbisBlock,
        pcm,
        channel_mask,
        channels,
        sample_rate,
        samples,
        primed_samples,
        reserved
    );
    // Function pointer assignments check every export's C declaration.
    source.push_str(
        "static uint32_t (*abi_version)(void) = &bale_vorbis_abi_version;\n\
         static void* (*create_dec)(const uint8_t*, size_t, const uint8_t*, size_t) = &bale_vorbis_create;\n\
         static int32_t (*decode_blk)(void*, const uint8_t*, size_t, BaleVorbisBlock*) = &bale_vorbis_decode;\n\
         static void (*reset_dec)(void*) = &bale_vorbis_reset;\n\
         static void (*destroy_dec)(void*) = &bale_vorbis_destroy;\n",
    );
    for (name, value) in [
        ("BALE_VORBIS_BLOCK", i64::from(BLOCK)),
        ("BALE_VORBIS_E_ARG", i64::from(E_ARG)),
        ("BALE_VORBIS_E_DATA", i64::from(E_DATA)),
        ("BALE_VORBIS_MAX_HEADER_SIZE", MAX_HEADER_SIZE as i64),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }

    let dir = std::env::temp_dir().join(format!("bale-vorbis-header-{}", std::process::id()));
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
