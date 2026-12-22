#[test]
fn bindings_match_both_wrapper_version_pins() {
    let bindings = include_str!("../src/ffmpeginteropx_bindings.rs");
    let version = bindings
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("// FFmpegInteropX.UWP.Lib version: "))
        .expect("binding version header");
    let wrapper: serde_json::Value =
        serde_json::from_str(include_str!("../../../scripts/ffmpeginteropx-wrapper.json")).unwrap();
    assert_eq!(wrapper["version"].as_str(), Some(version));

    let project = include_str!("../../../src/Bale.Xbox/Bale.Xbox.csproj");
    let pin = project
        .split_once("Include=\"FFmpegInteropX.UWP.Lib\" Version=\"[")
        .and_then(|(_, rest)| rest.split_once("]\""))
        .map(|(pin, _)| pin);
    assert_eq!(pin, Some(version));
}
