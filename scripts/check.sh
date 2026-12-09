#!/usr/bin/env bash
# The single entry point for every check. Hooks and CI call only this.
# Needs: cargo with rustfmt, clippy and llvm-tools; cargo-llvm-cov, cargo-audit, cargo-deny; jq; git;
# node and npm for web/.
# A PostgreSQL for the tests: APP_TEST_DATABASE_URL, from the environment or the git-ignored .env
# that scripts/dev-env.sh writes (compose.yaml is that database).
# COVERAGE_BASE (default origin/main) is the ref that changed-line coverage is measured against.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

# Tools this machine keeps off its PATH, if it says so in the git-ignored .tools/env.sh (the
# agent sandbox cannot install into the home directory: docs/STATUS.md).
if [ -f .tools/env.sh ]; then
  . .tools/env.sh
fi
. scripts/test-db-env.sh

step "a PostgreSQL for the tests (spec 7.11)"
scripts/db-ready.sh

step "format"
cargo fmt --all -- --check

step "lint"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "crate boundaries (spec 7.1)"
scripts/boundaries.sh

step "dependency pins (spec 8)"
scripts/pins.sh

step "container image rules (spec 7.10)"
scripts/image-lint.sh

step "SQL is a string literal at the call (spec 11)"
scripts/sql-lint.sh

step "script tests"
scripts/tests/workspace.sh
scripts/tests/boundaries.sh
scripts/tests/coverage.sh
scripts/tests/deny.sh
scripts/tests/ci.sh
scripts/tests/hooks.sh
scripts/tests/agent-setup.sh
scripts/tests/web.sh
scripts/tests/pins.sh
scripts/tests/app.sh
scripts/tests/image.sh
scripts/tests/sql-lint.sh
scripts/tests/check-db.sh
scripts/tests/clippy-sql.sh

step "tests with coverage"
cargo llvm-cov --workspace --locked --no-report

step "doc tests"
cargo test --workspace --locked --doc

step "coverage on changed lines (spec 7.11)"
scripts/coverage-changed.sh "${COVERAGE_BASE:-origin/main}" cargo llvm-cov report --lcov

step "dependency audits (spec 8)"
cargo audit --deny warnings
cargo deny --locked check

step "web: install from the lockfile"
# npm ci is slow, so it runs only when the lockfile is not the one node_modules was installed from.
if ! cmp -s web/package-lock.json web/node_modules/.installed-lock; then
  (cd web && npm ci --no-fund --no-audit)
  cp web/package-lock.json web/node_modules/.installed-lock
fi

step "web: format"
(cd web && npm run --silent format)

step "web: lint"
(cd web && npm run --silent lint)

step "web: type-check"
(cd web && npm run --silent typecheck)

step "web: tests with coverage"
(cd web && npm run --silent test)

step "web: coverage on changed lines (spec 7.11)"
COVERAGE_SUFFIXES="ts tsx" scripts/coverage-changed.sh "${COVERAGE_BASE:-origin/main}" scripts/lcov-absolute.sh web

step "web: build within the size budget (spec 7.9)"
(cd web && npm run --silent build)
scripts/web-size.sh web/dist

step "web: dependency audit (spec 8)"
(cd web && npm audit)

printf '\ncheck.sh: all checks passed\n'
