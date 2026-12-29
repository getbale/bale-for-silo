#!/usr/bin/env bash
# Push to origin main through the pre-push hook (the local checks; GitHub CI runs only on a manual production
# dispatch since 2026-12-04) and stop at the first failure with its reason.
#   scripts/push-main.sh [refspec]       default HEAD:main
# Exit: 0 = pushed, "pushed <sha>" printed; 1 = push or hook failed (reason printed).
set -uo pipefail
ref=${1:-HEAD:main}
log=$(mktemp); trap 'rm -f "$log"' EXIT
# Secrets never reach the terminal: drop URL and credential-looking lines from everything printed.
clean() { grep -vE "https?://|token|api_key" || true; }
if ! git push origin "$ref" >"$log" 2>&1; then
  echo "push-main: push failed" >&2
  clean <"$log" | grep -iE "error|fail|panicked|rejected|denied|warning:" | head -20 >&2
  echo "--- last lines ---" >&2
  clean <"$log" | tail -8 >&2
  exit 1
fi
clean <"$log" | grep -E "test result:|check-fxc:|recreated|docs only"
echo "pushed $(git rev-parse --short HEAD)"
