#!/usr/bin/env bash
# Regenerates the C# client that the tests compare the app's requests with (tests/Bale.Core.Tests/Reference/Api) from Silo's
# published OpenAPI document. The app has no use for it: it sends its requests from native/bale-core/src.
# Bump SILO_REF to compare with a newer server contract, then commit the result.
set -euo pipefail

SILO_REF="${SILO_REF:-a11f53a240aab4ea8a0ee976326b1fbeefb89139}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SPEC_DIR="$ROOT/.cache"
SPEC="$SPEC_DIR/silo-openapi-$SILO_REF.json"
OUTPUT=tests/Bale.Core.Tests/Reference/Api

mkdir -p "$SPEC_DIR"
if [[ ! -f "$SPEC" ]]; then
  curl -fsSL -o "$SPEC" \
    "https://raw.githubusercontent.com/Silo-Server/silo-server/$SILO_REF/contracts/api/v2/openapi.json"
fi

# The endpoints whose requests are compared; add an --include-path where a test needs another.
cd "$ROOT"
dotnet tool restore >/dev/null
dotnet kiota generate \
  --language CSharp \
  --openapi "$SPEC" \
  --class-name SiloApiClient \
  --namespace-name Bale.Core.Api \
  --output "$OUTPUT" \
  --exclude-backward-compatible \
  --clean-output \
  --log-level Warning \
  --include-path '/api/v2/auth/device/start' \
  --include-path '/api/v2/auth/device/poll' \
  --include-path '/api/v2/auth/device/cancel' \
  --include-path '/api/v2/auth/device/capability' \
  --include-path '/api/v2/auth/login' \
  --include-path '/api/v2/auth/providers' \
  --include-path '/api/v2/auth/refresh' \
  --include-path '/api/v2/auth/logout' \
  --include-path '/api/v2/account/me' \
  --include-path '/api/v2/profiles' \
  --include-path '/api/v2/profiles/{id}' \
  --include-path '/api/v2/profiles/{id}/verify-pin' \
  --include-path '/api/v2/calendar' \
  --include-path '/api/v2/history' \
  --include-path '/api/v2/home/capabilities' \
  --include-path '/api/v2/home/dismissals/{surface}/{item_id}' \
  --include-path '/api/v2/home/layout' \
  --include-path '/api/v2/home/sections' \
  --include-path '/api/v2/home/sections/{id}/items' \
  --include-path '/api/v2/catalog/items/{id}' \
  --include-path '/api/v2/catalog/items/{id}/collections' \
  --include-path '/api/v2/catalog' \
  --include-path '/api/v2/catalog/query' \
  --include-path '/api/v2/catalog/filters' \
  --include-path '/api/v2/library/{id}/collections' \
  --include-path '/api/v2/catalog/people' \
  --include-path '/api/v2/catalog/people/{id}' \
  --include-path '/api/v2/recommendations/similar/{item_id}' \
  --include-path '/api/v2/catalog/search/capabilities' \
  --include-path '/api/v2/user/libraries' \
  --include-path '/api/v2/library/{id}/sections' \
  --include-path '/api/v2/catalog/series/{id}/seasons' \
  --include-path '/api/v2/catalog/series/{id}/seasons/{num}/episodes' \
  --include-path '/api/v2/events/ws-ticket' \
  --include-path '/api/v2/favorites/{item_id}' \
  --include-path '/api/v2/watchlist/{item_id}' \
  --include-path '/api/v2/watched/{id}' \
  --include-path '/api/v2/audio-prefs/{series_id}' \
  --include-path '/api/v2/subtitle-prefs/{series_id}' \
  --include-path '/api/v2/playback/capabilities' \
  --include-path '/api/v2/playback/start' \
  --include-path '/api/v2/playback/{session_id}/progress' \
  --include-path '/api/v2/playback/{session_id}' \
  --include-path '/api/v2/playback/{session_id}/replan' \
  --include-path '/api/v2/markers/files/{file_id}#GET' \
  --include-path '/api/v2/recommendations/discover' \
  --include-path '/api/v2/requests/status' \
  --include-path '/api/v2/requests/discover' \
  --include-path '/api/v2/requests/search' \
  --include-path '/api/v2/requests/detail/{media_type}/{tmdb_id}' \
  --include-path '/api/v2/requests/mine' \
  --include-path '/api/v2/requests' \
  --include-path '/api/v2/requests/{id}/cancel' \
  --include-path '/api/v2/requests/{id}' \
  --include-path '/api/v2/capabilities/ratings' \
  --include-path '/api/v2/settings/contract' \
  --include-path '/api/v2/settings/contract/capabilities' \
  --include-path '/api/v2/settings/values/effective' \
  --include-path '/api/v2/settings/values/{key}' \
  --include-path '/api/v2/requests/follows/{media_type}/{tmdb_id}' \
  --include-path '/api/v2/profile/sections' \
  --include-path '/api/v2/profile/sections/settings' \
  --include-path '/api/v2/sections/recipes' \
  --include-path '/api/v2/collections#GET'

# Kiota leaves trailing spaces on some class lines; the pre-push whitespace check refuses them.
rg -l --null '[ \t]+$' "$OUTPUT" | xargs -0 -r sed -i 's/[ \t]*$//'
# In this namespace a bare ApiException is Bale's own class (ServerErrors.cs), not the one Kiota throws.
sed -i 's/ : ApiException, IParsable/ : global::Microsoft.Kiota.Abstractions.ApiException, IParsable/' "$OUTPUT/Models/Problem.cs"

echo "Generated client from Silo-Server/silo-server@$SILO_REF"
