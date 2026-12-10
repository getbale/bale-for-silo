//! Compile the debug DTS probe header as C and C++, checking its declaration and sync constant against Rust.
#![cfg(not(windows))]
use std::process::Command;

#[test]
fn c_and_cpp_header_match_rust() {
    let sync = u32::from_be_bytes(bale_gpu::dts_probe::DTS_SYNC);
    let source = format!(
        "#include \"bale_dts_probe.h\"\n\
         static uint32_t (*probe)(const uint8_t*, uint32_t, uint8_t*, uint32_t) = &bale_gpu_dts_probe;\n\
         CHECK(BALE_DTS_PROBE_SYNC == {sync}u);\n"
    );
    let dir = std::env::temp_dir().join(format!("bale-dts-probe-header-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (compiler, extension, standard, prefix) in [
        (
            "cc",
            "c",
            "-std=c11",
            "#define CHECK(x) _Static_assert(x, #x)\n",
        ),
        (
            "c++",
            "cpp",
            "-std=c++11",
            "#define CHECK(x) static_assert(x, #x)\n",
        ),
    ] {
        let path = dir.join(format!("layout.{extension}"));
        std::fs::write(&path, format!("{prefix}{source}")).unwrap();
        let result = Command::new(compiler)
            .args([
                standard,
                "-Werror",
                "-Wno-unused-variable",
                "-fsyntax-only",
                "-I",
            ])
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/include"))
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "header ({compiler}): {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}
