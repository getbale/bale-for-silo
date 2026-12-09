//! Compile the public TrueHD decoder header as C and C++, checking it against Rust's actual layout
//! and constants (the FFmpegInteropX fork includes it). Linux CI has cc/c++.
#![cfg(not(windows))]
use bale_gpu::truehd::*;
use std::mem::{align_of, offset_of, size_of};
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let mut source = String::from("#include <stddef.h>\n#include \"bale_truehd.h\"\n");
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
        BaleTrueHdBlock,
        pcm,
        channel_mask,
        channels,
        sample_rate,
        samples,
        skipped_units,
        samples_per_unit,
        reserved
    );
    // Function pointer assignments check every export's C declaration.
    source.push_str(
        "static uint32_t (*abi_version)(void) = &bale_truehd_abi_version;\n\
         static void* (*create_dec)(uint32_t) = &bale_truehd_create;\n\
         static int32_t (*push_pkt)(void*, const uint8_t*, size_t) = &bale_truehd_push;\n\
         static int32_t (*pull_blk)(void*, BaleTrueHdBlock*) = &bale_truehd_pull;\n\
         static void (*reset_dec)(void*) = &bale_truehd_reset;\n\
         static void (*destroy_dec)(void*) = &bale_truehd_destroy;\n",
    );
    for (name, value) in [
        ("BALE_TRUEHD_BLOCK", BLOCK),
        ("BALE_TRUEHD_NEED_INPUT", NEED_INPUT),
        ("BALE_TRUEHD_E_ARG", E_ARG),
        ("BALE_TRUEHD_E_DATA", E_DATA),
        ("BALE_TRUEHD_E_LAYOUT", E_LAYOUT),
    ] {
        source.push_str(&format!("CHECK({name} == ({value}));\n"));
    }

    let dir = std::env::temp_dir().join(format!("bale-truehd-header-{}", std::process::id()));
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
