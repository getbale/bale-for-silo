//! Links the program as an app's, and tells it which FFmpegInteropX the package has.

const PROJECT: &str = "../../src/Bale.Xbox/Bale.Xbox.csproj";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={PROJECT}");
    println!("cargo:rustc-env=BALE_WRAPPER_VERSION={}", wrapper_version());
    let var = |name| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") == "windows" && var("CARGO_CFG_TARGET_ENV") == "msvc" {
        // The flag of a program that only runs in an app container, as every UWP app does.
        println!("cargo:rustc-link-arg-bins=/APPCONTAINER");
        // The CRT's own debug files, which the SDK does not carry.
        println!("cargo:rustc-link-arg-bins=/IGNORE:4099");
    }
}

/// The version that the app in C# is pinned to, whose libraries the package has too.
fn wrapper_version() -> String {
    let project = std::fs::read_to_string(PROJECT).expect("Bale.Xbox.csproj is there");
    let pinned = project
        .lines()
        .find(|line| line.contains("<PackageReference Include=\"FFmpegInteropX.UWP.Lib\""))
        .and_then(|line| line.split("Version=\"").nth(1)?.split('"').next())
        .expect("Bale.Xbox.csproj names a version of FFmpegInteropX");
    pinned.trim_matches(['[', ']']).to_owned()
}
