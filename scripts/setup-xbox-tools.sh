#!/usr/bin/env bash
# Installs the tools that native/bale-xbox/package/build.sh needs, on x64 Linux, in one folder and without root. A new
# contributor and CI use the same ones: every version is pinned in scripts/xbox-tools.json, with its SHA-256 or git commit.
#
#   scripts/setup-xbox-tools.sh <folder>       about 5 GB while it runs, 2 GB after
#   . <folder>/env                             puts them on the PATH and sets XWIN_DIR and MSIX_TOOLS_DIR
#
# Running it again only installs what is missing or has another pin. Not from here: Rust (rustup, with the target
# x86_64-pc-windows-msvc), and these packages of the distribution, by their names on Ubuntu:
#
#   build-essential ca-certificates curl git jq libssl-dev openssl perl python3 unzip util-linux xz-utils zlib1g-dev zstd
#
# FXC and its Wine come with the first build (scripts/fxc/setup.sh), libass too (scripts/build-libass-native.sh).
# With the Windows headers and libraries you accept Microsoft's licence: https://go.microsoft.com/fwlink/?LinkId=2086102
set -euo pipefail
shopt -s inherit_errexit

SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PIN="$SCRIPTS/xbox-tools.json"

fail() {
  echo "setup-xbox-tools: $*" >&2
  exit 1
}
say() { echo "setup-xbox-tools: $*" >&2; }
pinned() { jq -er "$1" "$PIN"; }

[[ $# -eq 1 && -n "$1" ]] || fail "usage: $0 <folder>"
[[ "$(uname -sm)" == 'Linux x86_64' ]] || fail "the pinned tools are for x64 Linux"
for tool in cc c++ curl git jq make openssl perl python3 sha256sum tar unshare unzip xz zstd; do
  command -v "$tool" > /dev/null || fail "$tool is not installed (the packages are in this script's first lines)"
done
command -v cargo > /dev/null || fail "Rust is not installed: https://rustup.rs"
mkdir -p "$1"
TOOLS="$(cd "$1" && pwd)"
[[ "$TOOLS" != *[[:space:]]* ]] || fail "the folder's path must have no spaces: $TOOLS"
exec {LOCK}> "$TOOLS/.lock"
flock "$LOCK"
WORK="$TOOLS/.work"
rm -rf "${WORK:?}"
mkdir -p "$WORK" "$TOOLS/msix"
trap 'rm -rf "${WORK:?}"' EXIT

# download URL SHA256 FILE
download() {
  curl --fail --location --silent --show-error --retry 3 --output "$3" "$1" || fail "can't download $1"
  sha256sum --check --status <<< "$2  $3" || fail "SHA256 mismatch: expected $2 ($1)"
}

# archive NAME: downloads a pinned archive and unpacks it into .work/NAME, which it prints.
archive() {
  local file="$WORK/$1.archive" url
  local -a compression=()
  url="$(pinned ".archives[\"$1\"].url")"
  mkdir "$WORK/$1"
  download "$url" "$(pinned ".archives[\"$1\"].sha256")" "$file"
  # LLVM's is compressed with a window of 1 GB, which zstd refuses unless it is told so.
  if [[ "$url" == *.zst ]]; then compression=(--use-compress-program='zstd --long=30'); fi
  tar "${compression[@]}" -xf "$file" -C "$WORK/$1" "${@:2}"
  rm -f "$file"
  echo "$WORK/$1"
}

# once NAME PIN...: runs install_NAME, unless a finished run had the same pins. PIN is a jq path into xbox-tools.json.
once() {
  local name="$1" stamp="$TOOLS/.installed-$1" pins status
  shift
  pins="$(for each in "$@"; do pinned "$each | tojson"; done)"
  if [[ -f "$stamp" && "$(cat "$stamp")" == "$pins" ]]; then
    return
  fi
  say "installing $name"
  rm -f "$stamp"
  # Not "install || ...": bash would then go on after a command in it that failed.
  set +e
  (set -e && "install_$name") > "$WORK/log" 2>&1
  status=$?
  set -e
  if ((status != 0)); then
    # A parallel build goes on for hundreds of lines after the one that failed.
    echo "setup-xbox-tools: the first errors in the log of $name:" >&2
    grep -n -i -m 20 -E 'error|fatal' "$WORK/log" >&2 || true
    echo "setup-xbox-tools: its last lines:" >&2
    tail -n 40 "$WORK/log" >&2
    fail "installing $name failed"
  fi
  echo "$pins" > "$stamp"
}

# replace FROM TO: a finished folder takes the place of an older one.
replace() {
  rm -rf "${2:?}"
  mv "$1" "$2"
}

# The five programs that the build calls, and clang's own headers: the whole of LLVM is 10 GB.
install_llvm() {
  local from
  from="$(archive llvm --strip-components=1 --wildcards \
    '*/bin/clang' '*/bin/clang-[0-9]*' '*/bin/clang++' '*/bin/clang-cl' '*/bin/lld' '*/bin/lld-link' \
    '*/bin/llvm-ar' '*/bin/llvm-lib' '*/bin/llvm-rc' '*/lib/clang/*/include/*')"
  "$from/bin/clang-cl" --version
  replace "$from" "$TOOLS/llvm"
}

install_nasm() {
  local source
  source="$(archive nasm --strip-components=1)"
  (cd "$source" && ./configure --prefix="$WORK/nasm-made" && make -j "$JOBS" nasm)
  mkdir -p "$WORK/nasm-made"
  mv "$source/nasm" "$WORK/nasm-made/nasm"
  replace "$WORK/nasm-made" "$TOOLS/nasm"
}

install_uv() {
  local from
  from="$(archive uv --strip-components=1)"
  replace "$from" "$TOOLS/uv"
}

# From its source: the finished ones, on GitHub and PyPI, are linked with musl, whose memory allocator makes them take more
# than ten times as long to unpack the Windows headers.
install_cargo_xwin() {
  local source
  source="$(archive cargo-xwin --strip-components=1)"
  CARGO_TARGET_DIR="$WORK/cargo-xwin-target" cargo install --locked --no-track --jobs "$JOBS" --path "$source" \
    --root "$WORK/cargo-xwin-made"
  replace "$WORK/cargo-xwin-made/bin" "$TOOLS/cargo-xwin"
}

# Not from the distribution: these versions are known to build the two sources.
install_cmake() {
  printf 'cmake==%s --hash=sha256:%s\n' "$(pinned .cmake.version)" "$(pinned .cmake.wheel_sha256)" > "$WORK/cmake.txt"
  "$TOOLS/uv/uv" pip install --target "$WORK/cmake" --no-deps --only-binary :all: --require-hashes -r "$WORK/cmake.txt"
  replace "$WORK/cmake" "$TOOLS/cmake"
}

# fetch_source NAME: a pinned commit in $WORK/NAME.
fetch_source() {
  git init --quiet "$WORK/$1"
  git -C "$WORK/$1" fetch --quiet --depth 1 "$(pinned ".sources[\"$1\"].repository")" "$(pinned ".sources[\"$1\"].commit")"
  git -C "$WORK/$1" checkout --quiet FETCH_HEAD
}

# build_source NAME BUILD: a pinned commit, built with CMake in msix/BUILD.
build_source() {
  local source="$WORK/$1" build="$TOOLS/msix/$2"
  local -a options
  mapfile -t options < <(pinned ".sources[\"$1\"].options[]?")
  fetch_source "$1"
  rm -rf "${build:?}"
  PYTHONPATH="$TOOLS/cmake" "$TOOLS/cmake/bin/cmake" -S "$source" -B "$build" -G 'Unix Makefiles' \
    -DCMAKE_BUILD_TYPE=Release "${options[@]}"
  make -C "$build" -j "$JOBS"
}

install_makemsix() {
  build_source msix-packaging msix-build
  test -x "$TOOLS/msix/msix-build/bin/makemsix"
}

install_osslsigncode() {
  build_source osslsigncode osslsigncode-build
  "$TOOLS/msix/osslsigncode-build/osslsigncode" --version
}

# It writes resources.pri, the package's index of its pictures by size: Microsoft's makepri.exe doesn't run under Wine.
install_pri() {
  fetch_source pri-rs
  CARGO_TARGET_DIR="$WORK/pri-target" cargo install --locked --no-track --jobs "$JOBS" --path "$WORK/pri-rs" \
    --root "$WORK/pri-made"
  mkdir -p "$TOOLS/msix"
  replace "$WORK/pri-made/bin" "$TOOLS/msix/pri"
}

# Microsoft's headers and libraries, as cargo xwin unpacks them. It takes the list of the packages, with their SHA-256, from a
# "latest" address. A list that is there already it doesn't download, so it gets the pinned one, and an index of that one list.
install_windows() {
  local xwin="$WORK/xwin-cache/xwin" name try
  name="$(pinned .windows.manifest.name)"
  download "$(pinned .windows.manifest.url)" "$(pinned .windows.manifest.sha256)" "$WORK/packages"
  for try in 1 2 3; do
    mkdir -p "$xwin/dl"
    cp "$WORK/packages" "$xwin/dl/pkg_manifest_$name.vsman"
    jq '{channelItems: [{id: "pinned", type: "Manifest",
      payloads: [{fileName: "packages", sha256: .windows.manifest.name, url: .windows.manifest.url}]}]}' \
      "$PIN" > "$xwin/dl/manifest_17.json"
    # Without its own retries: before each one it deletes the pinned list.
    if XWIN_HTTP_RETRIES=0 XWIN_ARCH=x86_64 XWIN_VERSION=17 XWIN_CACHE_DIR="$WORK/xwin-cache" \
      XWIN_SDK_VERSION="$(pinned .windows.sdk)" XWIN_CRT_VERSION="$(pinned .windows.crt)" \
      "$TOOLS/cargo-xwin/cargo-xwin" xwin cache xwin; then
      break
    fi
    say "attempt $try failed"
  done
  [[ -f "$xwin/DONE" ]]
  mkdir -p "$TOOLS/windows"
  replace "$xwin" "$TOOLS/windows/xwin"
}

write_env() {
  cat > "$TOOLS/env" << ENV
# Written by scripts/setup-xbox-tools.sh, for native/bale-xbox/package/build.sh: . $TOOLS/env
export PATH="$TOOLS/llvm/bin:$TOOLS/nasm:$TOOLS/uv:$TOOLS/cargo-xwin:\$PATH"
export XWIN_DIR="$TOOLS/windows/xwin" MSIX_TOOLS_DIR="$TOOLS/msix"
ENV
}

JOBS="${JOBS:-4}"
once llvm .archives.llvm
once nasm .archives.nasm
once uv .archives.uv
once cargo_xwin '.archives["cargo-xwin"]'
once cmake .cmake
once makemsix .cmake '.sources["msix-packaging"]'
once osslsigncode .cmake .sources.osslsigncode
once pri '.sources["pri-rs"]'
once windows .windows
write_env
say "done. For a build: . $TOOLS/env"
