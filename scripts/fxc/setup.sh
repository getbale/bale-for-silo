# Sourced by scripts/fxc-wine.sh and scripts/check-fxc.sh. bale_fxc_setup makes sure the pinned fxc.exe and the pinned
# host Wine (both in scripts/fxc-tool.json) are downloaded, SHA256-checked and unpacked, and that a Wine prefix is
# initialised, then exports BALE_FXC_DIR (fxc.exe + d3dcompiler_47.dll), BALE_WINE (Wine's bin directory) and
# WINEPREFIX. Returns 2 on a setup problem. No container and no system packages: everything lives in two caches.
#
# fxc comes from Microsoft's official NuGet package (api.nuget.org flat container) and is used only as a build tool
# under the Windows SDK licence; its binaries are never committed. Cache: ${BALE_FXC_CACHE:-$HOME/.cache/bale-fxc}
# (~165 MB; the .nupkg is kept, so a re-extract needs no download), which also holds the Wine prefix (~1 GB).
# Wine is a portable vanilla build (Kron4ek/Wine-Builds, amd64-wow64: no 32-bit host libraries needed): ${BALE_WINE_CACHE:-$HOME/.cache/bale-wine}/<version>
# (~75 MB download, ~400 MB unpacked). The shader bytes come from Microsoft's d3dcompiler_47.dll (forced native),
# not from Wine.

# A symlinked cache (e.g. onto another drive) is used only while its target's parent exists, so a detached drive
# never gets files written into its empty mount point.
_bale_fxc_cache_ok() {
  local real
  [[ -L "$1" ]] || return 0
  real=$(readlink -m -- "$1")
  [[ -d "$real" ]] || { [[ -d "$(dirname -- "$real")" ]] && mkdir -p -- "$real"; } ||
    { echo "fxc: cache link $1 points at a missing location" >&2; return 2; }
}

# Download $1 to $2 unless it is there with SHA256 $3.
_bale_fxc_fetch() {
  if [[ ! -f "$2" ]] || ! echo "$3  $2" | sha256sum -c --quiet - >/dev/null 2>&1; then
    echo "fxc: downloading $1 (once)..." >&2
    curl -fsSL --retry 3 -o "$2.part" "$1" || { echo "fxc: download failed: $1" >&2; rm -f -- "$2.part"; return 2; }
    mv -f -- "$2.part" "$2"
  fi
  echo "$3  $2" | sha256sum -c --quiet - || { echo "fxc: SHA256 mismatch for $2 (pin in scripts/fxc-tool.json)" >&2; return 2; }
}

bale_fxc_setup() {
  local lock tool scripts pin cache wcache package version sha id dir nupkg stamp wver wurl wsha wdir tarball prefix rc
  scripts=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
  pin=$scripts/fxc-tool.json
  if [[ -n "${BALE_FXC_DIR-}" && -n "${BALE_WINE-}" && -n "${WINEPREFIX-}" ]]; then return 0; fi
  for tool in jq curl unzip tar flock unshare; do
    command -v "$tool" >/dev/null || { echo "fxc: $tool is not installed" >&2; return 2; }
  done
  package=$(jq -r .package "$pin"); version=$(jq -r .version "$pin"); sha=$(jq -r .sha256 "$pin")
  wver=$(jq -r .wine.version "$pin"); wurl=$(jq -r .wine.url "$pin"); wsha=$(jq -r .wine.sha256 "$pin")
  cache=${BALE_FXC_CACHE:-$HOME/.cache/bale-fxc}
  wcache=${BALE_WINE_CACHE:-$HOME/.cache/bale-wine}
  _bale_fxc_cache_ok "$cache" || return 2
  _bale_fxc_cache_ok "$wcache" || return 2
  mkdir -p -- "$cache" "$wcache" || return 2

  # Setup runs under one lock, so parallel builds never extract or wineboot at the same time.
  exec {lock}>"$cache/.setup.lock" || return 2
  flock "$lock"
  rc=0
  (
    set -o pipefail
    dir=$cache/$version
    stamp=$dir/x64/.verified
    if [[ "$(cat "$stamp" 2>/dev/null)" != "$sha" ]]; then
      mkdir -p -- "$dir" || exit 2
      id=${package,,}
      nupkg=$dir/$id.$version.nupkg
      _bale_fxc_fetch "https://api.nuget.org/v3-flatcontainer/$id/$version/$id.$version.nupkg" "$nupkg" "$sha" || exit 2
      rm -rf -- "$dir/x64"
      mkdir -p -- "$dir/x64"
      # shellcheck disable=SC2046 # word splitting of the pinned member list is intended
      unzip -q -j -o "$nupkg" $(jq -r '.files[]' "$pin") -d "$dir/x64" || { echo "fxc: extracting $nupkg failed" >&2; exit 2; }
      [[ -f "$dir/x64/fxc.exe" ]] || { echo "fxc: fxc.exe missing from $nupkg" >&2; exit 2; }
      echo "$sha" >"$stamp"
    fi

    wdir=$wcache/$wver
    stamp=$wdir/dist/.verified
    if [[ "$(cat "$stamp" 2>/dev/null)" != "$wsha" ]]; then
      mkdir -p -- "$wdir" || exit 2
      tarball=$wdir/${wurl##*/}
      _bale_fxc_fetch "$wurl" "$tarball" "$wsha" || exit 2
      rm -rf -- "$wdir/dist"
      mkdir -p -- "$wdir/dist"
      tar -xJf "$tarball" -C "$wdir/dist" --strip-components=1 || { echo "fxc: unpacking $tarball failed" >&2; exit 2; }
      [[ -x "$wdir/dist/bin/wine" ]] || { echo "fxc: bin/wine missing from $tarball" >&2; exit 2; }
      echo "$wsha" >"$stamp"
    fi

    # One prefix per Wine version; first start (the slow, flaky part of Wine) happens here, quietly and offline.
    prefix=$cache/wineprefix-$wver
    if [[ ! -f "$prefix/.ready" ]]; then
      echo "fxc: preparing the Wine prefix (once, ~30 s)..." >&2
      rm -rf -- "$prefix"
      mkdir -p -- "$prefix"
      WINEPREFIX=$prefix WINEARCH=win64 WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=" DISPLAY='' \
        timeout -s KILL 300 unshare -rcn -- sh -c '"$1/wine" wineboot --init && "$1/wineserver" -w' sh "$wdir/dist/bin" \
        >/dev/null 2>&1 || { echo "fxc: wineboot failed for $prefix" >&2; exit 2; }
      touch "$prefix/.ready"
    fi
  ) || rc=$?
  flock -u "$lock"; exec {lock}>&-
  (( rc == 0 )) || return 2
  export BALE_FXC_DIR=$cache/$version/x64 BALE_WINE=$wcache/$wver/dist/bin WINEPREFIX=$cache/wineprefix-$wver
}
