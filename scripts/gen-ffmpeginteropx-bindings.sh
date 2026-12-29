#!/usr/bin/env bash
# Writes native/bale-core/src/ffmpeginteropx_bindings.rs from the pinned FFmpegInteropX (scripts/ffmpeginteropx-wrapper.json).
#   scripts/gen-ffmpeginteropx-bindings.sh [output.rs]
# The package's downloads are kept in BALE_PARTS_CACHE, without it in .cache/ (native/bale-xbox/README.md).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
output=${1:-"$root/native/bale-core/src/ffmpeginteropx_bindings.rs"}
cache=${BALE_PARTS_CACHE:-"$root/.cache"}
pin="$root/scripts/ffmpeginteropx-wrapper.json"
version=$(jq -er .version "$pin")
uv run --script "$root/native/bale-xbox/package/fetch_parts.py" "$cache"
tmp=$(mktemp -d)
trap 'rm -r -- "$tmp"' EXIT
package="$cache/xbox-parts/$(jq -er .release_tag "$pin")/FFmpegInteropX.UWP.Lib.$version.nupkg"
unzip -q -j "$package" lib/uap10/FFmpegInteropX.winmd -d "$tmp"
winmd="$tmp/FFmpegInteropX.winmd"

# Version from the windows-rs revision that published windows 0.62.2.
cat > "$tmp/Cargo.toml" <<'TOML'
[package]
name = "gen-ffmpeginteropx"
version = "0.0.0"
edition = "2024"
[dependencies]
windows-bindgen = "=0.65.0"
TOML
mkdir "$tmp/src"
cat > "$tmp/src/main.rs" <<'RUST'
fn main() {
    // Unselected wrapper types leave unused vtable slots as opaque pointer-sized fields.
    let _ = windows_bindgen::bindgen(std::env::args().skip(1));
}
RUST

# What the film (native/bale-native/src/film), the output guard (native/bale-core) and native/bale-ui-test use.
types=(
    FFmpegMediaSource IFFmpegMediaSource IFFmpegMediaSourceStatics
    MediaSourceConfig IMediaSourceConfig GeneralConfig IGeneralConfig VideoConfig IVideoConfig AudioConfig IAudioConfig
    SubtitlesConfig ISubtitlesConfig HdrSupport VideoDecoderMode
    IStreamInfo VideoStreamInfo IVideoStreamInfo AudioStreamInfo IAudioStreamInfo SubtitleStreamInfo ISubtitleStreamInfo
    DecoderEngine HardwareDecoderStatus
    FFmpegInteropLogging IFFmpegInteropLoggingStatics ILogProvider LogLevel
)
cargo run --quiet --manifest-path "$tmp/Cargo.toml" -- \
    --in default "$winmd" --out "$tmp/bindings.rs" --flat --no-deps \
    --reference windows_future,flat,Windows.Foundation.IAsync* \
    --reference windows_collections,flat,Windows.Foundation.Collections.IVectorView \
    --reference windows_collections,flat,Windows.Foundation.Collections.IMapView \
    --reference windows,skip-root,Windows \
    --filter "${types[@]/#/FFmpegInteropX.}"

{
    printf '// FFmpegInteropX.UWP.Lib version: %s\n' "$version"
    cat "$tmp/bindings.rs"
} > "$output"
rustfmt --edition 2024 "$output"
