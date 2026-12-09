#!/usr/bin/env bash
# The single entry point for every check. Hooks and CI call only this.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "format"
cargo fmt --all -- --check

step "lint"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "tests"
cargo test --workspace --locked

step "workspace shape"
scripts/tests/workspace.sh

printf '\ncheck.sh: all checks passed\n'
