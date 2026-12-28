#!/usr/bin/env bash
# Builds and signs the package of Bale as a Rust program, on Linux. See ../README.md for the tools and the switches.
#
#   BALE_PACKAGE=<a Bale .msix> XWIN_DIR=<...> MSIX_TOOLS_DIR=<...> \
#     native/bale-xbox/package/build.sh [--release] [--as-bale] <version> <output folder>
#
# The version has four numbers, such as 0.1.0.1; the console needs a new one for each install.
set -euo pipefail

usage() {
  echo "Usage: $0 [--release] [--as-bale] <version, four numbers> <output folder>" >&2
  exit 2
}
features=(--features debug-probes) as_debug=(--debug) as_bale=() name=Bale.RustTest
while [[ "${1:-}" == --* ]]; do
  case "$1" in
    # What a user gets: without the debug probes.
    --release) features=() as_debug=() ;;
    # Bale's own identity: it takes the installed Bale's place, as an update.
    --as-bale) as_bale=(--as-bale) name=Bale.Xbox ;;
    *) usage ;;
  esac
  shift
done
[[ $# -eq 2 && "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ && -n "$2" ]] || usage
VERSION="$1" OUT="$2"
: "${BALE_PACKAGE:?Set BALE_PACKAGE to a finished Bale package (.msix), for its libraries}"
: "${XWIN_DIR:?Set XWIN_DIR to a Windows SDK splatted by xwin (the folder with crt/ and sdk/)}"
: "${MSIX_TOOLS_DIR:?Set MSIX_TOOLS_DIR to the folder with msix-build/ and osslsigncode-build/}"
MAKEMSIX="$MSIX_TOOLS_DIR/msix-build/bin/makemsix"
SIGN="$MSIX_TOOLS_DIR/osslsigncode-build/osslsigncode"
for tool in "$MAKEMSIX" "$SIGN"; do
  [[ -x "$tool" ]] || { echo "Not found: $tool" >&2; exit 2; }
done
[[ -f "$BALE_PACKAGE" ]] || { echo "Not found: $BALE_PACKAGE" >&2; exit 2; }
BALE_PACKAGE="$(realpath "$BALE_PACKAGE")"

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
CRATE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(cd "$CRATE/../.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$CRATE/target}"
TRIPLE=x86_64-pc-windows-msvc
LAYOUT="$TARGET/package/layout"
CERTS="$TARGET/package/certs"

# The crate's .cargo/config.toml (linker, static CRT) only applies from inside it. ring has C code, for which cargo-xwin
# finds clang-cl on the PATH.
cd "$CRATE"
cargo xwin build --release --locked --target "$TRIPLE" "${features[@]}"

rm -rf "${LAYOUT:?}"
mkdir -p "$LAYOUT"
cp "$TARGET/$TRIPLE/release/bale.exe" "$LAYOUT/"
uv run --script package/make-layout.py "${as_debug[@]}" "${as_bale[@]}" \
  "$BALE_PACKAGE" "$ROOT/src/Bale.Xbox/Package.appxmanifest" "$VERSION" "$LAYOUT"

# A throwaway certificate, kept so that a console that trusts it accepts the next build. Its subject is the publisher in the
# manifest.
if [[ ! -s "$CERTS/key.pem" || ! -s "$CERTS/cert.pem" ]]; then
  mkdir -p "$CERTS"
  chmod 700 "$CERTS"
  openssl req -x509 -newkey rsa:3072 -sha256 -nodes -days 365 -subj "/CN=Bale Development" \
    -addext keyUsage=critical,digitalSignature -addext extendedKeyUsage=codeSigning \
    -addext basicConstraints=critical,CA:FALSE \
    -keyout "$CERTS/key.pem" -out "$CERTS/cert.pem" 2> /dev/null
fi

UNSIGNED="$TARGET/package/unsigned.msix"
SIGNED="$OUT/${name}_${VERSION}_x64.msix"
rm -f "$UNSIGNED" "$OUT/$name"_*_x64.msix "$OUT/$name.cer"
LD_LIBRARY_PATH="$MSIX_TOOLS_DIR/msix-build/lib" "$MAKEMSIX" pack -d "$LAYOUT" -p "$UNSIGNED" > /dev/null
"$SIGN" sign -certs "$CERTS/cert.pem" -key "$CERTS/key.pem" -h sha256 -in "$UNSIGNED" -out "$SIGNED"
"$SIGN" verify -CAfile "$CERTS/cert.pem" -in "$SIGNED" > /dev/null
openssl x509 -in "$CERTS/cert.pem" -outform DER -out "$OUT/$name.cer"
rm -f "$UNSIGNED"
echo "$SIGNED"
