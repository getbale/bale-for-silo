#!/usr/bin/env bash
# Installs a Bale build on an Xbox in Developer Mode through Windows Device Portal, then launches it.
#
#   XBOX_HOST=192.168.1.50 scripts/deploy-xbox.sh <dir>      the output folder of native/bale-xbox/package/build.sh
#   XBOX_HOST=192.168.1.50 BALE_RUN_ID=<id> scripts/deploy-xbox.sh   a production CI run's package
#
# Set XBOX_USER and XBOX_PASS too if Device Portal authentication is turned on in Dev Home.
set -euo pipefail

. "$(dirname "${BASH_SOURCE[0]}")/xbox-host.sh"
xbox_host_resolve || { xbox_host_help; exit 2; }
xbox_lock_check || exit 3
HOST="$XBOX_HOST"
BASE="https://$HOST:11443"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

DIR="${1:-}"
if [[ -z "$DIR" ]]; then
  # Pushes build no package (owner 2026-12-04: CI builds packages only for a production run). Test
  # packages are built locally and installed with the <dir> form; a CI run is installed by its id.
  RUN_ID="${BALE_RUN_ID:-}"
  if [[ -z "$RUN_ID" ]]; then
    echo "Pass a package folder (a local test build), or set BALE_RUN_ID to a production CI run." >&2
    exit 2
  fi
  CONCLUSION="$(gh run view "$RUN_ID" --json conclusion -q .conclusion)"
  if [[ "$CONCLUSION" != success ]]; then
    echo "CI run $RUN_ID ended '$CONCLUSION'; not deploying it." >&2
    exit 1
  fi
  DIR="$ROOT/.cache/build-$RUN_ID"
  if [[ ! -d "$DIR" ]]; then
    echo "Downloading CI build $RUN_ID..."
    gh run download "$RUN_ID" --name bale-xbox-x64 --dir "$DIR"
  fi
  # Each build is ~100 MB and re-downloadable from CI: keep only the newest few.
  ls -dt "$ROOT/.cache"/build-* 2>/dev/null | tail -n +"$(( ${BALE_KEEP_BUILDS:-3} + 1 ))" | xargs -r rm -rf
fi

mapfile -t MSIX_FILES < <(find "$DIR" -name '*.msix' -not -path '*/Dependencies/*')
if (( ${#MSIX_FILES[@]} > 1 )); then
  echo "More than one .msix in $DIR; keep only the one to install:" >&2
  printf '  %s\n' "${MSIX_FILES[@]}" >&2
  exit 1
fi
MSIX="${MSIX_FILES[0]:-}"
# native/bale-xbox/package/build.sh names the certificate as the package, without its version.
CER="${MSIX%_*_x64.msix}.cer"
[[ -f "$CER" ]] || CER="$(find "$DIR" -name '*.cer' | head -n1)"
mapfile -t DEPS < <(find "$DIR" -path '*/Dependencies/x64/*' \( -name '*.appx' -o -name '*.msix' \))
[[ -n "$MSIX" ]] || { echo "No .msix found in $DIR" >&2; exit 1; }

# Local packages may not use the CI filename, but their manifest still identifies the build. Its identity name is the
# development one (Bale.ClientForSilo) unless a production build took the Store's (docs/store-readiness.md).
MANIFEST="$(unzip -p "$MSIX" AppxManifest.xml 2>/dev/null || true)"
IDENTITY_PATTERN='<Identity[[:space:]][^>]*>'
IDENTITY=""
[[ "$MANIFEST" =~ $IDENTITY_PATTERN ]] && IDENTITY="${BASH_REMATCH[0]}"
PACKAGE_NAME="Bale.ClientForSilo"
NAME_PATTERN="[[:space:]]Name=[\"']([A-Za-z0-9.-]+)[\"']"
[[ "$IDENTITY" =~ $NAME_PATTERN ]] && PACKAGE_NAME="${BASH_REMATCH[1]}"
EXPECTED_VERSION="$(basename "$MSIX" | cut -d_ -f2)"
if [[ ! "$EXPECTED_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  EXPECTED_VERSION=""
  VERSION_PATTERN="[[:space:]]Version=[\"']([0-9]+\.[0-9]+\.[0-9]+\.[0-9]+)[\"']"
  if [[ "$IDENTITY" =~ $VERSION_PATTERN ]]; then
    EXPECTED_VERSION="${BASH_REMATCH[1]}"
  fi
fi
if [[ -z "$EXPECTED_VERSION" ]]; then
  echo "Warning: Could not determine the MSIX version; cannot verify which Bale build was installed." >&2
fi

JAR="$WORK/cookies"
CURL=(curl -sSk --cookie-jar "$JAR" --cookie "$JAR")
[[ -n "${XBOX_USER:-}" ]] && CURL+=(--user "$XBOX_USER:${XBOX_PASS:-}")

# Device Portal wants its CSRF cookie echoed back as a header on every POST.
"${CURL[@]}" -f -o /dev/null "$BASE/api/os/info"
# After a console restart the jar can hold two CSRF-Token cookies; send only the newest (two lines break the header).
CSRF="$(awk '$6 == "CSRF-Token" { token = $7 } END { print token }' "$JAR")"

# Reinstalling the version that is already installed leaves the app running but drops its inbound networking (debug
# port 8790 times out while Bale logs "listening"); relaunches, more reinstalls and a console restart don't clear it,
# only installing a different version does (docs/rust-port.md, "The same version twice"). The same version is the same CI build, so
# skip the install and relaunch it instead. BALE_FORCE_REINSTALL=1 reinstalls anyway.
installed_packages() {
  "${CURL[@]}" -f "$BASE/api/app/packagemanager/packages" \
    | jq -c --arg prefix "${PACKAGE_NAME}_" '[.InstalledPackages[] | select(.PackageFullName | startswith($prefix))]'
}
SKIP_INSTALL=0
if [[ -n "$EXPECTED_VERSION" && "${BALE_FORCE_REINSTALL:-0}" != 1 ]]; then
  PACKAGE="$(installed_packages | jq -c --arg version "$EXPECTED_VERSION" \
    'map(select(([.Version.Major, .Version.Minor, .Version.Build, .Version.Revision] | join(".")) == $version)) | first')"
  if [[ "$PACKAGE" != "null" ]]; then
    SKIP_INSTALL=1
    echo "Bale $EXPECTED_VERSION is already installed; relaunching it instead of reinstalling the same version."
  fi
fi

if (( SKIP_INSTALL == 0 )); then
FORM=(-F "package=@$MSIX")
[[ -n "$CER" ]] && FORM+=(-F "certificate=@$CER")
for i in "${!DEPS[@]}"; do FORM+=(-F "dependency$i=@${DEPS[$i]}"); done

echo "Installing $(basename "$MSIX") on $HOST..."
"${CURL[@]}" -f -o /dev/null -H "X-CSRF-Token: $CSRF" "${FORM[@]}" \
  "$BASE/api/app/packagemanager/package?package=$(basename "$MSIX")"

# 204 while installing, 200 when done, 404 until the install has registered (allow a few),
# anything else is a failure with a JSON reason.
NOT_STARTED=0
while true; do
  STATUS="$("${CURL[@]}" -o "$WORK/state" -w '%{http_code}' "$BASE/api/app/packagemanager/state")"
  case "$STATUS" in
    204) sleep 2 ;;
    404) (( ++NOT_STARTED < 10 )) || { echo "Install never started: $(cat "$WORK/state")" >&2; exit 1; }; sleep 1 ;;
    200) break ;;
    *) echo "Install failed ($STATUS): $(cat "$WORK/state")" >&2; exit 1 ;;
  esac
done

# State can report success without installing the build, and the package list can briefly
# contain both versions. Allow 20 seconds for the exact build to appear before launching it.
for (( ATTEMPT=0; ATTEMPT<=10; ATTEMPT++ )); do
  PACKAGES="$(installed_packages)"
  if [[ -z "$EXPECTED_VERSION" ]]; then
    PACKAGE="$(jq -c 'max_by([.Version.Major, .Version.Minor, .Version.Build, .Version.Revision])' <<<"$PACKAGES")"
    break
  fi
  PACKAGE="$(jq -c --arg version "$EXPECTED_VERSION" \
    'map(select(([.Version.Major, .Version.Minor, .Version.Build, .Version.Revision] | join(".")) == $version)) | first' <<<"$PACKAGES")"
  [[ "$PACKAGE" != "null" ]] && break
  if (( ATTEMPT < 10 )); then sleep 2; fi
done
if [[ -n "$EXPECTED_VERSION" && "$PACKAGE" == "null" ]]; then
  VERSIONS="$(jq -r 'map([.Version.Major, .Version.Minor, .Version.Build, .Version.Revision] | join("."))
                     | unique | if length == 0 then "(none installed)" else join(", ") end' <<<"$PACKAGES")"
  echo "Install reported success, but the console still has Bale $VERSIONS, not $EXPECTED_VERSION. Re-run the deploy; if it keeps failing, restart the console." >&2
  exit 1
fi
fi

INSTALLED_VERSION="$(jq -r '[.Version.Major, .Version.Minor, .Version.Build, .Version.Revision] | join(".")' <<<"$PACKAGE")"
(( SKIP_INSTALL )) || echo "Installed Bale $INSTALLED_VERSION."

b64uri() { printf %s "$1" | base64 -w0 | jq -sRr @uri; }
APPID="$(b64uri "$(jq -r .PackageRelativeId <<<"$PACKAGE")")"
FULLNAME="$(b64uri "$(jq -r .PackageFullName <<<"$PACKAGE")")"

# A relaunch stops the running copy first; launching a running app only brings it to the front.
if (( SKIP_INSTALL )); then
  "${CURL[@]}" -o /dev/null -X DELETE -H "X-CSRF-Token: $CSRF" "$BASE/api/taskmanager/app?package=$FULLNAME" || true
  sleep 3
fi

# The console keeps this setting per installed version, so each deploy needs it, or a crash leaves no report.
PLAIN_NAME="$(jq -r '.PackageFullName | @uri' <<<"$PACKAGE")"
"${CURL[@]}" -f -o /dev/null --data '' -H "X-CSRF-Token: $CSRF" \
  "$BASE/api/debug/dump/usermode/crashcontrol?packageFullName=$PLAIN_NAME" \
  || echo "Warning: could not turn on crash dumps for Bale $INSTALLED_VERSION." >&2

# A restart or a dev-mode update signs the console out, and the launch then fails with HTTP 400 (0x8004090a).
XBOX_HOST="$XBOX_HOST" "$(dirname "$0")/xbox-signin.sh" || echo "Warning: could not sign the console user in; the launch may fail." >&2
# Launch once and explain a failure instead of leaving the caller waiting on an app that never starts.
LAUNCH_BODY="$WORK/launch"
LAUNCH_CODE="$("${CURL[@]}" -o "$LAUNCH_BODY" -w '%{http_code}' --data '' -H "X-CSRF-Token: $CSRF" \
  "$BASE/api/taskmanager/app?appid=$APPID&package=$FULLNAME" || true)"
if [[ "$LAUNCH_CODE" != 200 ]]; then
  ERROR_CODE="$(jq -r '.ErrorCode // empty' "$LAUNCH_BODY" 2>/dev/null || true)"
  echo "Installed Bale $INSTALLED_VERSION, but the launch failed: HTTP $LAUNCH_CODE${ERROR_CODE:+ (ErrorCode $ERROR_CODE)}." >&2
  case "$ERROR_CODE" in
    -2147219190) echo "0x8004090a: the console user is signed out; run scripts/xbox-signin.sh (or sign in on the console), then launch again." >&2 ;;
    -2147219196) echo "0x80040904: the app started and died at once. Look for a new crash dump (scripts/bale-debug.sh alive; enable dumps for this package, see AGENTS.md) before blaming the console." >&2 ;;
    *) echo "Check scripts/bale-debug.sh alive for a crash dump; if the console is mid-restart, try again in a minute." >&2 ;;
  esac
  exit 1
fi
echo "Launched Bale $INSTALLED_VERSION."
