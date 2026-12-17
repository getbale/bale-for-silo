#!/usr/bin/env bash
# Drop-in fxc.exe for Linux: `FXC=scripts/fxc-wine.sh cargo check ...` makes native/bale-gpu/build.rs compile the
# real shaders. Runs Microsoft's pinned fxc.exe under a pinned portable host Wine (scripts/fxc/setup.sh,
# scripts/fxc-tool.json) without network access (unshare -rcn), with fxc's own arguments, exit code, stdout and
# stderr; absolute Linux paths in the arguments become Z:\ paths, and Z:\ paths in fxc's output become Linux paths
# again. Retries a run that hangs or dies in Wine startup. Parallel runs share one prefix and its wineserver.
# Normally driven by scripts/check-fxc.sh; exit 2 = setup problem (download, SHA or wineboot failed).
set -uo pipefail
# shellcheck source=fxc/setup.sh
source "$(dirname "${BASH_SOURCE[0]}")/fxc/setup.sh"
bale_fxc_setup || exit 2

args=()
for arg in "$@"; do
  # An absolute path has a second slash; fxc's own flags (/T, /Fo, /nologo) do not.
  if [[ "$arg" == /*/* ]]; then
    real=$(realpath -m -- "$arg")
    arg="Z:${real//\//\\}"
  fi
  args+=("$arg")
done
export WINEDEBUG=-all WINEARCH=win64 WINEDLLOVERRIDES="mscoree,mshtml=;d3dcompiler_47=n" DISPLAY=''

out=$(mktemp) err=$(mktemp)
trap 'rm -f "$out" "$err"' EXIT
for attempt in 1 2 3; do
  # -c keeps our own uid, so the prefix stays ours and parallel runs find the same wineserver socket.
  timeout -s KILL 90 unshare -rcn -- "$BALE_WINE/wine" "$BALE_FXC_DIR/fxc.exe" "${args[@]}" >"$out" 2>"$err"
  rc=$?
  # 0 = compiled, 1 with fxc's own verdict = shader errors; anything else is Wine trouble.
  if [[ $rc -eq 0 ]] || { [[ $rc -eq 1 ]] && grep -qE 'error X[0-9]+|compilation failed' "$out" "$err"; }; then
    break
  fi
  echo "fxc-wine: attempt $attempt failed (exit $rc)$([[ $attempt -lt 3 ]] && echo ', retrying')" >&2
done
# Z:\a\b\c.hlsli(95,34-77) -> /a/b/c.hlsli(95,34-77)
unwine() { perl -pe 's{Z:(\\[^\s():]*)}{$1 =~ tr|\\\\|/|r}ge'; }
unwine <"$out"
unwine <"$err" >&2
exit "$rc"
