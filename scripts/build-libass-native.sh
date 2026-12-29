#!/usr/bin/env bash
# Builds libass with FreeType, FriBidi and HarfBuzz as static x64 libraries for native/bale-gpu, on Linux: the counterpart of
# build-libass-native.ps1, with the same pins (scripts/libass-native.json) and the same options. The code is compiled for the UWP
# app partition (WINAPI_FAMILY_APP), so that libass uses its WinRT DirectWrite font provider, against the static CRT (/MT) that
# bale_gpu.dll links.
#
#   XWIN_DIR=<...> scripts/build-libass-native.sh
#
# Prints the folder with lib/, licenses/ and SOURCES.txt: BALE_LIBASS_DIR for cargo. It lies in the cache (BALE_PARTS_CACHE, by
# default the repository's ignored .cache/) and is built once per pin, recipe and compiler; after that no network is needed.
# Needs clang-cl, clang, lld-link, llvm-lib and llvm-rc of one LLVM on the PATH, nasm 3.02, uv, jq, curl and unshare.
set -euo pipefail

SCRIPTS="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PIN="$SCRIPTS/libass-native.json"
CACHE="${BALE_PARTS_CACHE:-$SCRIPTS/../.cache}/libass"
# Meson's version and hash are pinned for every system. Ninja's hash is that of its Linux wheel; nasm has no such wheel.
NINJA_LINUX_SHA256=65a24341b5ac09fcadcc37082660be40a94174e51a937fabf6e2cae26225fa2c
NASM='NASM version 3.02 '

fail() {
  echo "build-libass-native: $*" >&2
  exit 1
}
pinned() { jq -er --arg name "$1" ".sources[\$name].$2" "$PIN"; }

: "${XWIN_DIR:?Set XWIN_DIR to a Windows SDK splatted by xwin (the folder with crt/ and sdk/)}"
XWIN_DIR="$(realpath "$XWIN_DIR")"
for tool in clang-cl clang clang++ lld-link llvm-lib llvm-rc nasm uv jq curl unshare python3; do
  command -v "$tool" > /dev/null || fail "$tool is not on the PATH"
done
[[ "$(nasm -v)" == "$NASM"* ]] || fail "expected ${NASM}on the PATH, found: $(nasm -v)"
# Without the InstalledDir line: it is a local path, and SOURCES.txt ships in the package.
COMPILER="$(clang-cl --version | sed '/^InstalledDir:/d')"

mkdir -p "$CACHE/downloads"
CACHE="$(cd "$CACHE" && pwd)"
KEY="$({ cat "$PIN" "${BASH_SOURCE[0]}"; echo "$COMPILER"; } | sha256sum | cut -c1-16)"
OUTPUT="$CACHE/$KEY"
# Two builds with one cache take turns.
exec {LOCK}> "$CACHE/.lock"
flock "$LOCK"
if [[ -f "$OUTPUT/SOURCES.txt" ]]; then
  echo "$OUTPUT"
  exit 0
fi
# From here on only the last line goes to the standard output.
exec {RESULT}>&1 1>&2
echo "build-libass-native: building libass $(pinned libass version) (once)"

# A fixed folder: its path is in the objects, and through them in what bale_gpu.dll is made of.
WORK="$CACHE/build"
rm -rf "${WORK:?}"
mkdir -p "$WORK/made/lib" "$WORK/made/licenses"
trap 'rm -rf "${WORK:?}"' EXIT
SOURCE="$WORK/libass-$(pinned libass version)"

# download NAME: the pinned source in the cache, checked; prints its path.
download() {
  local url hash file
  url="$(pinned "$1" url)" hash="$(pinned "$1" sha256)"
  file="$CACHE/downloads/${url##*/}"
  # Ubuntu's sha256sum prints a missing file's name to the standard output, --status or not.
  if [[ ! -f "$file" ]] || ! sha256sum --check --status <<< "$hash  $file"; then
    curl --fail --location --silent --show-error --retry 2 --max-time 180 --output "$file.part" "$url" ||
      fail "can't download $1. It is needed once: build with a network connection, or put the file from $url at $file"
    sha256sum --check --status <<< "$hash  $file.part" || fail "$1 SHA256 mismatch: expected $hash ($url)"
    mv -f "$file.part" "$file"
  fi
  echo "$file"
}

install_tools() {
  {
    printf 'meson==%s --hash=sha256:%s\n' "$(jq -er .tools.meson.version "$PIN")" "$(jq -er .tools.meson.wheel_sha256 "$PIN")"
    printf 'ninja==%s --hash=sha256:%s\n' "$(jq -er .tools.ninja.version "$PIN")" "$NINJA_LINUX_SHA256"
  } > "$WORK/requirements.txt"
  uv pip install --quiet --target "$WORK/python" --no-deps --only-binary :all: --require-hashes -r "$WORK/requirements.txt"
}

# libass is unpacked, the three others become its Meson subprojects. Meson checks the same hashes once more.
unpack_sources() {
  local name file directory
  file="$(download libass)"
  tar -xf "$file" -C "$WORK"
  mkdir -p "$SOURCE/subprojects/packagecache"
  for name in freetype2 fribidi harfbuzz; do
    file="$(download "$name")"
    directory="$(pinned "$name" directory)"
    cp "$file" "$SOURCE/subprojects/packagecache/"
    cat > "$SOURCE/subprojects/$name.wrap" << WRAP
[wrap-file]
directory = $directory
source_url = $(pinned "$name" url)
source_filename = ${file##*/}
source_hash = $(pinned "$name" sha256)

[provide]
dependency_names = $name
WRAP
  done
}

# change FILE FROM TO: replaces a line's text and stops when the source no longer has it.
change() {
  grep -q "$2" "$1" || fail "nothing to change in ${1#"$WORK/"}: a new version of the source?"
  sed -i "s/$2/$3/" "$1"
}

patch_sources() {
  local name directory
  for name in freetype2 harfbuzz; do
    directory="$(pinned "$name" directory)"
    tar -xf "$SOURCE/subprojects/packagecache/$directory.tar.xz" -C "$SOURCE/subprojects"
  done
  # The app partition of this SDK hides getenv. FreeType reads FREETYPE_PROPERTIES by default, even without one.
  change "$SOURCE/subprojects/$(pinned freetype2 directory)/include/freetype/config/ftoption.h" \
    '^#define FT_CONFIG_OPTION_ENVIRONMENT_PROPERTIES$' '#undef FT_CONFIG_OPTION_ENVIRONMENT_PROPERTIES'
  # Clang refuses the SDK's NAN, which is arithmetic, in a constexpr.
  change "$SOURCE/subprojects/$(pinned harfbuzz directory)/src/hb-ot-layout-common.hh" \
    'static constexpr float INVALID = NAN;' 'static constexpr float INVALID = __builtin_nanf("");'
  # The C++ header names getenv and system, which only the desktop has: this copy without them comes first.
  mkdir "$WORK/uwp-include"
  sed '/using _CSTD \(getenv\|system\);/d' "$XWIN_DIR/crt/include/cstdlib" > "$WORK/uwp-include/cstdlib"
}

write_cross_files() {
  cat > "$WORK/windows.ini" << 'CROSS'
[binaries]
c = 'clang-cl'
cpp = 'clang-cl'
c_ld = 'lld-link'
cpp_ld = 'lld-link'
ar = 'llvm-lib'
nasm = 'nasm'
windres = 'llvm-rc'

[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'

[properties]
needs_exe_wrapper = true

[built-in options]
c_args = ['-DWINAPI_FAMILY=WINAPI_FAMILY_APP', '-D_WIN32_WINNT=0x0A00']
cpp_args = ['-DWINAPI_FAMILY=WINAPI_FAMILY_APP', '-D_WIN32_WINNT=0x0A00', '-DHB_NO_GETENV']
CROSS
  # For the programs that run during the build (FriBidi's tables): else Meson takes the system's compiler, perhaps with a cache.
  printf "[binaries]\nc = 'clang'\ncpp = 'clang++'\n" > "$WORK/native.ini"
}

# As in build-libass-native.ps1; HarfBuzz needs C++14 with this compiler.
OPTIONS=(
  '--buildtype=release' '-Db_ndebug=true' '-Db_vscrt=mt' '-Ddefault_library=static'
  '--wrap-mode=nodownload' '--force-fallback-for=freetype2,fribidi,harfbuzz'
  '-Ddirectwrite=enabled' '-Dfontconfig=disabled' '-Dcoretext=disabled' '-Dasm=enabled'
  '-Dlibunibreak=disabled' '-Drequire-system-font-provider=true'
  '-Dtest=disabled' '-Dcompare=disabled' '-Dprofile=disabled' '-Dfuzz=disabled' '-Dcheckasm=disabled'
  # FreeType: stdio font streams (no Win32 mmap ftsystem.c), its own zlib for WOFF/gzip, nothing else.
  '-Dfreetype2:mmap=disabled' '-Dfreetype2:zlib=internal' '-Dfreetype2:bzip2=disabled'
  '-Dfreetype2:png=disabled' '-Dfreetype2:brotli=disabled' '-Dfreetype2:harfbuzz=disabled'
  '-Dfreetype2:tests=disabled'
  '-Dfribidi:docs=false' '-Dfribidi:bin=false' '-Dfribidi:tests=false'
  '-Dharfbuzz:glib=disabled' '-Dharfbuzz:gobject=disabled' '-Dharfbuzz:cairo=disabled'
  '-Dharfbuzz:chafa=disabled' '-Dharfbuzz:png=disabled' '-Dharfbuzz:zlib=disabled'
  '-Dharfbuzz:icu=disabled' '-Dharfbuzz:freetype=disabled' '-Dharfbuzz:raster=disabled'
  '-Dharfbuzz:vector=disabled' '-Dharfbuzz:gpu=disabled' '-Dharfbuzz:gpu_demo=disabled'
  '-Dharfbuzz:subset=disabled' '-Dharfbuzz:tests=disabled' '-Dharfbuzz:introspection=disabled'
  '-Dharfbuzz:cpp_std=c++14'
  '-Dharfbuzz:docs=disabled' '-Dharfbuzz:utilities=disabled'
)

# offline NAME ARGS...: runs a tool with the Windows headers and libraries and without the network.
offline() {
  local include="$WORK/uwp-include;$XWIN_DIR/crt/include" lib="$XWIN_DIR/crt/lib/x86_64" part
  for part in ucrt shared um winrt; do include+=";$XWIN_DIR/sdk/include/$part"; done
  for part in ucrt um; do lib+=";$XWIN_DIR/sdk/lib/$part/x86_64"; done
  (cd "$WORK" && PYTHONPATH="$WORK/python" INCLUDE="$include" LIB="$lib" PATH="$WORK/python/bin:$PATH" \
    timeout -s KILL 900 unshare --net --map-current-user -- "$@")
}

compile() {
  offline python3 -m mesonbuild.mesonmain setup "$WORK/build" "$SOURCE" \
    --cross-file "$WORK/windows.ini" --native-file "$WORK/native.ini" "${OPTIONS[@]}"
  offline python3 -m mesonbuild.mesonmain compile -C "$WORK/build" -j "${JOBS:-4}"
}

# Meson calls a static library lib<name>.a, also for Windows; rustc wants <name>.lib. Each must ask for the static CRT alone.
collect_libraries() {
  local name directives
  local -a found
  for name in ass freetype fribidi harfbuzz; do
    mapfile -t found < <(find "$WORK/build" -type f \( -name "lib$name.a" -o -name "$name.lib" \))
    [[ ${#found[@]} == 1 ]] || fail "expected one static library for $name, found ${#found[@]}"
    directives="$(grep -aoiE '/DEFAULTLIB:("[^"]*"|[^[:space:][:cntrl:]]+)' "${found[0]}" || true)"
    if grep -qiE '/DEFAULTLIB:"?(msvcrt|msvcprt|vcruntime|ucrt)(\.lib)?("|$)' <<< "$directives"; then
      fail "$name asks for the DLL CRT; bale_gpu.dll has the static one"
    fi
    grep -qiE '/DEFAULTLIB:"?libcmt' <<< "$directives" || fail "$name does not ask for the static CRT (libcmt)"
    cp "${found[0]}" "$WORK/made/lib/$name.lib"
  done
}

collect_licenses() {
  local name folder
  for name in libass freetype2 fribidi harfbuzz; do
    folder="$SOURCE"
    [[ "$name" == libass ]] || folder="$SOURCE/subprojects/$(pinned "$name" directory)"
    cp "$folder/$(pinned "$name" license_file)" "$WORK/made/licenses/${name%2}.txt"
  done
}

write_sources() {
  echo 'Bale libass Linux cross-build, static x64 libraries, WINAPI_FAMILY_APP, static CRT (/MT).'
  echo 'FreeType and HarfBuzz environment overrides are disabled because the UWP UCRT headers omit getenv.'
  echo 'The C++ cstdlib overlay omits the desktop-only getenv and system aliases.'
  echo 'HarfBuzz uses the Clang constexpr quiet NaN builtin for its scalar-cache sentinel.'
  jq -r '.sources | to_entries[] | "\(.key) \(.value.version) (\(.value.license))\n  source: \(.value.url)\n  sha256: \(.value.sha256)"' "$PIN"
  echo "$COMPILER"
  "$WORK/python/bin/ninja" --version
  # Not the day on which it was compiled: that differs from machine to machine.
  nasm -v | sed 's/ compiled on .*//'
  printf 'Meson %s\n' "$(jq -r .tools.meson.version "$PIN")"
  printf '  %s\n' "${OPTIONS[@]}"
}

install_tools
unpack_sources
patch_sources
write_cross_files
compile
collect_libraries
collect_licenses
write_sources > "$WORK/made/SOURCES.txt"
rm -rf "${OUTPUT:?}"
mv "$WORK/made" "$OUTPUT"
echo "$OUTPUT" >&"$RESULT"
