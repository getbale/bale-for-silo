//! Compile the public ALAC decoder header as C and C++, checking it against Rust's actual layout
//! and constants (the FFmpegInteropX fork includes it). Linux CI has cc/c++.
#![cfg(not(windows))]
use bale_gpu::alac::*;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_alac.h\"\n");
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
        BaleAlacBlock,
        pcm,
        channel_mask,
        channels,
        bits_per_sample,
        sample_rate,
        samples,
        reserved
    );
    // Function pointer assignments check every export's C declaration.
    source.push_str(
        "static uint32_t (*abi_version)(void) = &bale_alac_abi_version;\n\
         static void* (*create_dec)(const uint8_t*, size_t) = &bale_alac_create;\n\
         static int32_t (*decode_blk)(void*, const uint8_t*, size_t, BaleAlacBlock*) = &bale_alac_decode;\n\
         static void (*destroy_dec)(void*) = &bale_alac_destroy;\n",
    );
    for (name, value) in [
        ("BALE_ALAC_BLOCK", BLOCK),
        ("BALE_ALAC_E_ARG", E_ARG),
        ("BALE_ALAC_E_DATA", E_DATA),
        ("BALE_ALAC_CONFIG_SIZE", CONFIG_SIZE as i32),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }

    let dir = std::env::temp_dir().join(format!("bale-alac-header-{}", std::process::id()));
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
