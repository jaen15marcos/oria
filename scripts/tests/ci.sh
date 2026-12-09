#!/usr/bin/env bash
# Acceptance test for M0-02: the CI workflow runs scripts/check.sh, then builds, with pinned actions.
set -euo pipefail
cd "$(dirname "$0")/../.."

ci=.github/workflows/ci.yml
fail=0

need() {
  if ! grep -Eq -- "$2" "$ci"; then
    echo "FAIL $ci: $1"
    fail=1
  fi
}

need "does not run on pull requests" '^  pull_request:$'
need "does not run on pushes to main" '^    branches: \[main\]$'
need "does not run scripts/check.sh" '^        run: scripts/check\.sh$'
need "does not build with the lockfile" '^        run: cargo build --workspace --release --locked$'
need "does not fetch full history for changed-line coverage" '^          fetch-depth: 0( |$)'
need "does not pin the Rust toolchain" '^  RUST_TOOLCHAIN: "[0-9]+\.[0-9]+\.[0-9]+"$'
need "does not pin Node" '^  NODE_VERSION: "[0-9]+\.[0-9]+\.[0-9]+"$'
need "does not install the pinned Node" '^          node-version: \$\{\{ env\.NODE_VERSION \}\}$'
need "does not install Node with a pinned action" '^        uses: actions/setup-node@[0-9a-f]{40} '
need "does not write .env for the database" '^          scripts/dev-env\.sh$'
need "does not start the PostgreSQL of compose.yaml" '^          docker compose up --detach --wait --quiet-pull$'
need "does not build and drive the container image" '^        run: scripts/image-smoke\.sh$'
need "does not run the image job after the check" '^    needs: check$'

# The database is started before the check, and by nothing but compose.yaml.
start=$(grep -n '^          docker compose up ' "$ci" | head -n 1 | cut -d: -f1)
check=$(grep -n '^        run: scripts/check\.sh$' "$ci" | head -n 1 | cut -d: -f1)
if [ -z "$start" ] || [ -z "$check" ] || [ "$start" -ge "$check" ] || grep -Eq '^\s*services:|postgres:[0-9]' "$ci"; then
  echo "FAIL $ci: PostgreSQL is not started from compose.yaml before scripts/check.sh"
  fail=1
fi

# Read-only token, and nothing wider anywhere in the file.
if [ "$(grep -A1 '^permissions:$' "$ci" | tail -n 1)" != "  contents: read" ] || grep -Eq 'write-all|: write( |$)' "$ci"; then
  echo "FAIL $ci: permissions are not read-only"
  fail=1
fi

# Every action is pinned to a full commit, not a tag that can move.
if grep -E '^\s*(- )?uses:' "$ci" | grep -Evq '@[0-9a-f]{40}( |$)'; then
  echo "FAIL $ci: an action is not pinned to a commit"
  fail=1
fi

[ "$fail" -eq 0 ] && echo "ok ci: check.sh then build, read-only token, pinned actions and toolchain"
exit "$fail"
