//! Links the program as an app's, and tells it which FFmpegInteropX the package has.

const PIN: &str = "../../scripts/ffmpeginteropx-wrapper.json";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={PIN}");
    println!("cargo:rustc-env=BALE_WRAPPER_VERSION={}", wrapper_version());
    let var = |name| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") == "windows" && var("CARGO_CFG_TARGET_ENV") == "msvc" {
        // The flag of a program that only runs in an app container, as every UWP app does.
        println!("cargo:rustc-link-arg-bins=/APPCONTAINER");
        // The CRT's own debug files, which the SDK does not carry.
        println!("cargo:rustc-link-arg-bins=/IGNORE:4099");
    }
}

/// The pinned version, which package/build.sh puts into the package.
fn wrapper_version() -> String {
    let pin = std::fs::read_to_string(PIN).expect("ffmpeginteropx-wrapper.json is there");
    pin.lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("\"version\": \"")?
                .split('"')
                .next()
        })
        .expect("ffmpeginteropx-wrapper.json names a version")
        .to_owned()
}
