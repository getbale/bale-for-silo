/// scripts/gen-ffmpeginteropx-bindings.sh writes them from the wrapper that the package gets (package/pins.py reads the same pin).
#[test]
fn bindings_match_the_pinned_wrapper() {
    let bindings = include_str!("../src/ffmpeginteropx_bindings.rs");
    let version = bindings
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("// FFmpegInteropX.UWP.Lib version: "))
        .expect("binding version header");
    let wrapper: serde_json::Value =
        serde_json::from_str(include_str!("../../../scripts/ffmpeginteropx-wrapper.json")).unwrap();
    assert_eq!(wrapper["version"].as_str(), Some(version));
}
