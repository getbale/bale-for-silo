#!/usr/bin/env bash
# The compiler wrapper that build.sh gives cargo (RUSTC_WRAPPER): takes the repository's folder out of the paths in this
# repository's own crates, so that a package neither tells where it was built nor depends on it. Panic messages then say
# native/bale-ui/src/grid.rs.
#
# Only for these crates: with the folder among everyone's flags, sccache would keep the dependencies once for each worktree.
# build.sh takes the other folders out itself, which are the same for all worktrees.
set -euo pipefail

flags=()
if [[ "${CARGO_MANIFEST_DIR:-}/" == "${BALE_REPOSITORY:?build.sh sets it}"/* ]]; then
  flags=("--remap-path-prefix=$BALE_REPOSITORY=")
fi
if command -v sccache > /dev/null; then
  exec sccache "$@" "${flags[@]}"
fi
exec "$@" "${flags[@]}"
