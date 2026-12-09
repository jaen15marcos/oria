#!/usr/bin/env bash
# The single entry point for every check. Hooks and CI call only this.
# Needs: cargo with rustfmt, clippy and llvm-tools; cargo-llvm-cov, cargo-audit, cargo-deny; jq; git.
# COVERAGE_BASE (default origin/main) is the ref that changed-line coverage is measured against.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "format"
cargo fmt --all -- --check

step "lint"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "crate boundaries (spec 7.1)"
scripts/boundaries.sh

step "script tests"
scripts/tests/workspace.sh
scripts/tests/boundaries.sh
scripts/tests/coverage.sh
scripts/tests/deny.sh
scripts/tests/ci.sh
scripts/tests/hooks.sh
scripts/tests/agent-setup.sh

step "tests with coverage"
cargo llvm-cov --workspace --locked --no-report

step "doc tests"
cargo test --workspace --locked --doc

step "coverage on changed lines (spec 7.11)"
scripts/coverage-changed.sh "${COVERAGE_BASE:-origin/main}" cargo llvm-cov report --lcov

step "dependency audits (spec 8)"
cargo audit --deny warnings
cargo deny --locked check

# The TypeScript checks (format, lint, type-check, tests, npm audit) arrive with the front end.
# Fail closed so the front end cannot land without them.
if [ -e web/package.json ]; then
  echo "FAIL web/ exists but scripts/check.sh has no TypeScript checks yet; add them in the same change"
  exit 1
fi

printf '\ncheck.sh: all checks passed\n'
