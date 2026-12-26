#!/usr/bin/env bash
# Builds and signs the test app's package on Linux. See README.md for the two tool folders.
#
#   XWIN_DIR=<...> MSIX_TOOLS_DIR=<...> native/bale-ui-test/build.sh <version> <output folder>
#
# For playing films, BALE_PACKAGE=<a Bale .msix> adds its libraries.
# The version has four numbers, such as 0.1.0.1; the console needs a new one for each install.
# The packaging steps follow FerroUI's Linux build of its UWP samples (MIT licence).
set -euo pipefail

VERSION="${1:-}" OUT="${2:-}"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ || -z "$OUT" || $# -ne 2 ]]; then
  echo "Usage: $0 <version, four numbers> <output folder>" >&2
  exit 2
fi
: "${XWIN_DIR:?Set XWIN_DIR to a Windows SDK splatted by xwin (the folder with crt/ and sdk/)}"
: "${MSIX_TOOLS_DIR:?Set MSIX_TOOLS_DIR to the folder with msix-build/ and osslsigncode-build/}"
MAKEMSIX="$MSIX_TOOLS_DIR/msix-build/bin/makemsix"
SIGN="$MSIX_TOOLS_DIR/osslsigncode-build/osslsigncode"
for tool in "$MAKEMSIX" "$SIGN"; do
  [[ -x "$tool" ]] || { echo "Not found: $tool" >&2; exit 2; }
done

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
CRATE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$CRATE/../.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$CRATE/target}"
TRIPLE=x86_64-pc-windows-msvc
LAYOUT="$TARGET/package/layout"
CERTS="$TARGET/package/certs"

# The crate's .cargo/config.toml (linker, static CRT) only applies from inside it.
cd "$CRATE"
export LIB="$XWIN_DIR/crt/lib/x86_64;$XWIN_DIR/sdk/lib/ucrt/x86_64;$XWIN_DIR/sdk/lib/um/x86_64"
cargo build --release --locked --target "$TRIPLE" --features debug-server

rm -rf "${LAYOUT:?}"
mkdir -p "$LAYOUT/Assets/Fonts"
cp "$TARGET/$TRIPLE/release/bale-ui-test.exe" "$LAYOUT/"
for font in InterVariable.ttf InterTight-Black.ttf Inter-OFL.txt; do
  cp "$ROOT/src/Bale.Xbox/Assets/Fonts/$font" "$LAYOUT/Assets/Fonts/"
done
uv run --script make-assets.py "$LAYOUT/Assets"
sed "/<Identity /s/Version=\"[^\"]*\"/Version=\"$VERSION\"/" AppxManifest.xml > "$LAYOUT/AppxManifest.xml"
if [[ -n "${BALE_PACKAGE:-}" ]]; then
  uv run --script add-bale-libraries.py "$BALE_PACKAGE" "$LAYOUT"
fi

# A throwaway certificate, kept so that a console that trusts it accepts the next build.
if [[ ! -s "$CERTS/key.pem" || ! -s "$CERTS/cert.pem" ]]; then
  mkdir -p "$CERTS"
  chmod 700 "$CERTS"
  openssl req -x509 -newkey rsa:3072 -sha256 -nodes -days 365 -subj "/CN=Bale UI Test" \
    -addext keyUsage=critical,digitalSignature -addext extendedKeyUsage=codeSigning \
    -addext basicConstraints=critical,CA:FALSE \
    -keyout "$CERTS/key.pem" -out "$CERTS/cert.pem" 2> /dev/null
fi

NAME="Bale.UiTest_${VERSION}_x64"
UNSIGNED="$TARGET/package/unsigned.msix"
rm -f "$UNSIGNED" "$OUT"/Bale.UiTest*.msix "$OUT"/Bale.UiTest*.cer
LD_LIBRARY_PATH="$MSIX_TOOLS_DIR/msix-build/lib" "$MAKEMSIX" pack -d "$LAYOUT" -p "$UNSIGNED" > /dev/null
"$SIGN" sign -certs "$CERTS/cert.pem" -key "$CERTS/key.pem" -h sha256 -in "$UNSIGNED" -out "$OUT/$NAME.msix"
"$SIGN" verify -CAfile "$CERTS/cert.pem" -in "$OUT/$NAME.msix" > /dev/null
openssl x509 -in "$CERTS/cert.pem" -outform DER -out "$OUT/Bale.UiTest.cer"
rm -f "$UNSIGNED"
echo "$OUT/$NAME.msix"
