#!/usr/bin/env bash
# Builds, signs and checks the package of Bale as a Rust program, on Linux, from this repository and the pinned downloads
# (scripts/*.json) alone. See ../README.md for the tools, the variables and the switches.
#
#   XWIN_DIR=<...> MSIX_TOOLS_DIR=<...> \
#     native/bale-xbox/package/build.sh [--release] [--as-bale] <version> <output folder>
#
# The version has four numbers, such as 0.1.0.1; the console needs a new one for each install.
set -euo pipefail

usage() {
  echo "Usage: $0 [--release] [--as-bale] <version, four numbers> <output folder>" >&2
  exit 2
}
kind=debug as_bale=() name=Bale.RustTest
while [[ "${1:-}" == --* ]]; do
  case "$1" in
    # What a user gets: without the debug probes.
    --release) kind=release ;;
    # Bale's own identity: it takes the installed Bale's place, as an update.
    --as-bale) as_bale=(--as-bale) name=Bale.Xbox ;;
    *) usage ;;
  esac
  shift
done
[[ $# -eq 2 && "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ && -n "$2" ]] || usage
VERSION="$1" OUT="$2"
checked_as="$kind" as_debug=() program_features=() gpu_features=()
if [[ $kind == debug ]]; then
  as_debug=(--debug) program_features=(--features debug-probes) gpu_features=(--features "stage-timing,debug-probes")
elif [[ $name == Bale.Xbox ]]; then
  checked_as=store
  # check_package.py says so too, but only after the build.
  [[ "$VERSION" == *.0 ]] || { echo "The Store needs 0 as the last number of --release --as-bale: $VERSION" >&2; exit 2; }
fi

: "${XWIN_DIR:?Set XWIN_DIR to the folder xwin/ in the cache of cargo xwin (with crt/ and sdk/)}"
: "${MSIX_TOOLS_DIR:?Set MSIX_TOOLS_DIR to the folder with msix-build/, osslsigncode-build/ and pri/}"
MAKEMSIX="$MSIX_TOOLS_DIR/msix-build/bin/makemsix"
SIGN="$MSIX_TOOLS_DIR/osslsigncode-build/osslsigncode"
PRI="$MSIX_TOOLS_DIR/pri/pri"
for tool in "$MAKEMSIX" "$SIGN" "$PRI"; do
  [[ -x "$tool" ]] || { echo "Not found: $tool" >&2; exit 2; }
done
for tool in cargo clang-cl uv openssl jq; do
  command -v "$tool" > /dev/null || { echo "$tool is not on the PATH" >&2; exit 2; }
done
XWIN_DIR="$(realpath "$XWIN_DIR")"
# cargo xwin takes the headers and libraries from <its cache>/xwin, and downloads them there when they are missing.
[[ "${XWIN_DIR##*/}" == xwin && -f "$XWIN_DIR/DONE" ]] ||
  { echo "$XWIN_DIR is not the finished folder xwin/ of cargo xwin's cache; 'cargo xwin cache xwin' makes one" >&2; exit 2; }
export XWIN_DIR XWIN_CACHE_DIR="${XWIN_DIR%/*}" XWIN_ARCH=x86_64

mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
CRATE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(cd "$CRATE/../.." && pwd)"
TARGET="$(realpath -m "${CARGO_TARGET_DIR:-$CRATE/target}")"
export BALE_PARTS_CACHE="${BALE_PARTS_CACHE:-$ROOT/.cache}"
mkdir -p "$BALE_PARTS_CACHE"
BALE_PARTS_CACHE="$(cd "$BALE_PARTS_CACHE" && pwd)"
TRIPLE=x86_64-pc-windows-msvc
BUILT="$TARGET/$TRIPLE/release"
LAYOUT="$TARGET/package/layout"
CERTS="$TARGET/package/certs"
as_store=() certificate=''
if [[ $checked_as == store ]]; then as_store=(--store); fi
# Now, not after the build: it refuses a half-set identity of the Store.
PUBLISHER="$(uv run --script "$CRATE/package/identity.py" "${as_store[@]}")"
# The Store's is another certificate, beside the development one.
if [[ "$PUBLISHER" != 'CN=Bale Development' ]]; then certificate=store-; fi
KEY="$CERTS/${certificate}key.pem" CERTIFICATE="$CERTS/${certificate}cert.pem"

# Panic messages hold the paths of the sources. They must not tell where a package was built, nor may the package depend on it:
# rustc.sh takes out the repository's folder, this the folders of the toolchain and of the dependencies. What rustc puts in the
# place of the standard library's sources, when they are not installed, is /rustc/<commit>.
list() { printf '%s\n' "$@" | jq --raw-input --null-input --compact-output '[inputs]'; }
SYSROOT="$(rustc --print sysroot)" CARGO_FOLDER="${CARGO_HOME:-$HOME/.cargo}"
RUSTC_COMMIT="$(rustc --version --verbose | sed -n 's/^commit-hash: //p')"
REMAPPED="$(list "--remap-path-prefix=$CARGO_FOLDER=/cargo" "--remap-path-prefix=$SYSROOT/lib/rustlib/src/rust=/rustc/$RUSTC_COMMIT")"
export RUSTC_WRAPPER="$CRATE/package/rustc.sh" BALE_REPOSITORY="$ROOT"

# build CRATE FEATURES...: from inside the crate, whose .cargo/config.toml (linker, static CRT) only applies there. ring has C
# code, for which cargo xwin finds clang-cl on the PATH.
build() {
  (cd "$ROOT/native/$1" && cargo xwin build --release --locked --target "$TRIPLE" --target-dir "$TARGET" \
    --config "target.$TRIPLE.rustflags=$REMAPPED" "${@:2}")
}

uv run --script "$CRATE/package/check_notices.py"
uv run --script "$CRATE/package/fetch_parts.py" "${as_debug[@]}" "$BALE_PARTS_CACHE"
BALE_LIBASS_DIR="$("$ROOT/scripts/build-libass-native.sh")"
# Without FXC the library would be built with empty shaders.
export BALE_LIBASS_DIR FXC="$ROOT/scripts/fxc-wine.sh"
build bale-gpu "${gpu_features[@]}"
build bale-xbox "${program_features[@]}"

rm -rf "${LAYOUT:?}"
mkdir -p "$LAYOUT"
uv run --script "$CRATE/package/make_layout.py" "${as_debug[@]}" "${as_bale[@]}" --cache "$BALE_PARTS_CACHE" \
  --libass "$BALE_LIBASS_DIR" --program "$BUILT/bale.exe" --gpu-library "$BUILT/bale_gpu.dll" "$VERSION" "$LAYOUT"
# resources.pri: the manifest names a picture without its size, and this says which file has it.
"$PRI" new "$LAYOUT" > /dev/null
uv run --script "$CRATE/package/picture_index.py" "$LAYOUT/resources.pri"

# A throwaway certificate, kept so that a console that trusts it accepts the next build. Its subject is the publisher in the
# manifest, which signing requires.
subject="$(openssl x509 -in "$CERTIFICATE" -noout -subject -nameopt RFC2253 2> /dev/null || true)"
if [[ ! -s "$KEY" || "$subject" != "subject=$PUBLISHER" ]]; then
  mkdir -p "$CERTS"
  chmod 700 "$CERTS"
  openssl req -x509 -newkey rsa:3072 -sha256 -nodes -days 365 -subj "/$PUBLISHER" \
    -addext keyUsage=critical,digitalSignature -addext extendedKeyUsage=codeSigning \
    -addext basicConstraints=critical,CA:FALSE \
    -keyout "$KEY" -out "$CERTIFICATE" 2> /dev/null
fi

UNSIGNED="$TARGET/package/unsigned.msix"
SIGNED="$TARGET/package/${name}_${VERSION}_x64.msix"
rm -f "$UNSIGNED" "$SIGNED" "$OUT/$name"_*_x64.msix "$OUT/$name.cer"
LD_LIBRARY_PATH="$MSIX_TOOLS_DIR/msix-build/lib" "$MAKEMSIX" pack -d "$LAYOUT" -p "$UNSIGNED" > /dev/null
"$SIGN" sign -certs "$CERTIFICATE" -key "$KEY" -h sha256 -in "$UNSIGNED" -out "$SIGNED"
"$SIGN" verify -CAfile "$CERTIFICATE" -in "$SIGNED" > /dev/null
rm -f "$UNSIGNED"
# A package that breaks a rule never reaches the output folder.
uv run --script "$CRATE/package/check_package.py" "--$checked_as" --cache "$BALE_PARTS_CACHE" "$SIGNED"
mv "$SIGNED" "$OUT/"
openssl x509 -in "$CERTIFICATE" -outform DER -out "$OUT/$name.cer"
echo "$OUT/${SIGNED##*/}"
