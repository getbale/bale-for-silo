fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let var = |name| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") == "windows" && var("CARGO_CFG_TARGET_ENV") == "msvc" {
        // The flag of a program that only runs in an app container, as every UWP app does.
        println!("cargo:rustc-link-arg-bins=/APPCONTAINER");
        // The CRT's own debug files, which the SDK does not carry.
        println!("cargo:rustc-link-arg-bins=/IGNORE:4099");
    }
}
