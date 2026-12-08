# shellcheck shell=bash
# Finds the Xbox for the console scripts. Source it, then call xbox_host_resolve.
#
# Order: an explicit XBOX_HOST always wins (no probing; a name is pinned to its address, see below). Otherwise the usual local names are tried, in order,
# and the first one whose Device Portal (port 11443) answers is used: XBOX_HOST_CANDIDATES if set, else
# "XBOX.lan XBOX.local XBOX xbox.home.arpa". A console's IPv4 address is often a dynamic DHCP lease, so a name
# that the router's DNS (or mDNS) keeps up to date is more reliable than a fixed IP. If nothing answers,
# xbox_host_resolve returns 1 and the caller prints xbox_host_help.

XBOX_HOST_DEFAULT_CANDIDATES="XBOX.lan XBOX.local XBOX xbox.home.arpa"

xbox_host_resolve() {
  local name="${XBOX_HOST:-}" candidate
  if [[ -z "$name" ]]; then
    for candidate in ${XBOX_HOST_CANDIDATES:-$XBOX_HOST_DEFAULT_CANDIDATES}; do
      # A warm cached address for this name skips probing (and DNS) entirely.
      if xbox_host_cached "$candidate"; then return 0; fi
      # Device Portal answers on HTTPS 11443 in Developer Mode, whatever app is running.
      if curl -sk --max-time 3 -o /dev/null "https://$candidate:11443/api/os/info" 2>/dev/null; then
        name="$candidate"
        break
      fi
    done
    [[ -n "$name" ]] || return 1
  fi
  export XBOX_HOST="$name"
  xbox_host_pin "$name"
  return 0
}

# Name lookups on some routers are slow or time out now and then (2026-12-08: a 3 s lookup timeout dropped one key
# of a sequence and the rest went astray). So a name is looked up once and its IPv4 address kept in a cache file
# outside the repo; while the scripts keep using it (each use refreshes it) it stays warm, and after
# XBOX_HOST_IP_TTL seconds idle (default 1800) it is looked up again, since a DHCP lease can move. An IP in XBOX_HOST
# is used as is. XBOX_HOST_REFRESH=1 drops the cache; xbox_host_forget does the same from a script.
XBOX_HOST_CACHE="${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/bale-xbox-host"

xbox_host_cached() {
  local name="$1" cached_name cached_ip age
  [[ "${XBOX_HOST_REFRESH:-0}" == 1 ]] && { rm -f "$XBOX_HOST_CACHE"; return 1; }
  [[ -f "$XBOX_HOST_CACHE" ]] || return 1
  read -r cached_name cached_ip < "$XBOX_HOST_CACHE" || return 1
  [[ "$cached_name" == "$name" && -n "$cached_ip" ]] || return 1
  age=$(( $(date +%s) - $(stat -c %Y "$XBOX_HOST_CACHE") ))
  (( age <= ${XBOX_HOST_IP_TTL:-1800} )) || return 1
  touch "$XBOX_HOST_CACHE"
  export XBOX_HOST="$cached_ip" XBOX_HOST_NAME="$name"
}

xbox_host_pin() {
  local name="$1" ip
  if [[ "$name" =~ ^[0-9]+(\.[0-9]+){3}$ ]]; then return 0; fi
  xbox_host_cached "$name" && return 0
  ip="$(getent ahostsv4 "$name" 2>/dev/null | awk 'NR == 1 { print $1 }')"
  [[ -n "$ip" ]] || return 0   # keep using the name if it doesn't resolve here
  curl -sk --max-time 3 -o /dev/null "https://$ip:11443/api/os/info" 2>/dev/null || return 0
  (umask 077; printf '%s %s\n' "$name" "$ip" > "$XBOX_HOST_CACHE")
  export XBOX_HOST="$ip" XBOX_HOST_NAME="$name"
}

xbox_host_forget() { rm -f "$XBOX_HOST_CACHE"; }

xbox_host_help() {
  echo "Couldn't find the Xbox at ${XBOX_HOST_CANDIDATES:-$XBOX_HOST_DEFAULT_CANDIDATES}." >&2
  echo "Set XBOX_HOST to the console's name or IP (Dev Home shows it; also Settings > General > Network settings >" >&2
  echo "Advanced settings), or XBOX_HOST_CANDIDATES to the names to try. Developer Mode must be on." >&2
}

# The shared console lock (the machine-wide `xbox-lock` tool; threads take it instead of sending claim messages).
# xbox_lock_check refuses (returns 1, with who holds it) when another holder has the console; a free console or a
# missing tool passes, so the owner's own runs and other machines are unaffected. The holder name defaults to Bale.
xbox_lock_check() {
  command -v xbox-lock >/dev/null 2>&1 || return 0
  xbox-lock check "${XBOX_LOCK_HOLDER:-Bale}" || {
    echo "Console held by another thread; wait for it to release (xbox-lock status), or set XBOX_LOCK_HOLDER." >&2
    return 1
  }
}
