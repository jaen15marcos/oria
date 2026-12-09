#!/usr/bin/env bash
# Acceptance test for M0-04: the front-end checks are wired into scripts/check.sh and CI,
# the size budget and the coverage path helper work, and the dependencies are pinned.
set -euo pipefail
cd "$(dirname "$0")/../.."

fail=0
tmp=$(mktemp -d "${TMPDIR:-/tmp}/web.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

bad() {
  echo "FAIL web: $*"
  fail=1
}

# 1. check.sh runs every front-end check, each as its own line (so none is commented out or chained away).
check=scripts/check.sh
while IFS= read -r line; do
  grep -qxF -- "$line" "$check" || bad "$check lacks the line: $line"
done << 'LINES'
  (cd web && npm ci --no-fund --no-audit)
(cd web && npm run --silent format)
(cd web && npm run --silent lint)
(cd web && npm run --silent typecheck)
(cd web && npm run --silent test)
COVERAGE_SUFFIXES="ts tsx" scripts/coverage-changed.sh "${COVERAGE_BASE:-origin/main}" scripts/lcov-absolute.sh web
(cd web && npm run --silent build)
scripts/web-size.sh web/dist
(cd web && npm audit)
LINES

# The npm scripts are the real tools, with nothing that lets a finding through.
script() { jq -r --arg name "$1" '.scripts[$name] // ""' web/package.json; }
[ "$(script format)" = "prettier --check ." ] || bad "the format script is not 'prettier --check .'"
[ "$(script lint)" = "eslint --max-warnings 0 ." ] || bad "the lint script is not 'eslint --max-warnings 0 .'"
[ "$(script typecheck)" = "tsc --noEmit" ] || bad "the typecheck script is not 'tsc --noEmit'"
[ "$(script test)" = "vitest run --coverage" ] || bad "the test script is not 'vitest run --coverage'"
[ "$(script build)" = "vite build" ] || bad "the build script is not 'vite build'"
jq -e '.compilerOptions.strict == true' web/tsconfig.json > /dev/null || bad "tsconfig.json is not strict"

# 2. Every dependency is pinned to an exact version, and the lockfile is committed.
loose=$(jq -r '(.dependencies + .devDependencies) | to_entries[]
  | select(.value | test("^[0-9]+\\.[0-9]+\\.[0-9]+$") | not) | "\(.key)@\(.value)"' web/package.json)
[ -z "$loose" ] || bad "not pinned to an exact version: $loose"
count=$(jq '(.dependencies + .devDependencies) | length' web/package.json)
[ "$count" -gt 0 ] || bad "web/package.json lists no dependencies"
[ -s web/package-lock.json ] || bad "web/package-lock.json is missing"

# 3. Nothing from the "Do not add" list of spec section 8, directly or through another package.
banned=$(jq -r '.packages | keys[] | sub("^.*node_modules/"; "")
  | select(. == "@hey-api/openapi-ts" or . == "openapi-typescript")' web/package-lock.json)
[ -z "$banned" ] || bad "banned package in the lockfile: $banned"
major=$(jq -r '.packages["node_modules/typescript"].version // "missing"' web/package-lock.json)
case "$major" in
  6.*) ;;
  *) bad "TypeScript must be version 6 (spec section 8 bans 7), found $major" ;;
esac

# 4. The size budget fails closed.
mkdir -p "$tmp/small/assets" "$tmp/big/assets" "$tmp/empty/assets"
printf 'console.log("hello");\n' > "$tmp/small/assets/a.js"
head -c 300000 /dev/urandom > "$tmp/big/assets/a.js" # random bytes do not compress
printf 'body{}\n' > "$tmp/empty/assets/a.css"
scripts/web-size.sh "$tmp/small" > /dev/null || bad "web-size.sh fails a build under the budget"
if scripts/web-size.sh "$tmp/big" > /dev/null; then bad "web-size.sh passes a build over the budget"; fi
if scripts/web-size.sh "$tmp/empty" > /dev/null; then bad "web-size.sh passes a build with no JavaScript"; fi
if scripts/web-size.sh "$tmp/absent" > /dev/null; then bad "web-size.sh passes a missing build"; fi

# 5. The coverage path helper makes relative names absolute, in a path with a space and a backslash.
project="$tmp/pro\\ject dir"
mkdir -p "$project/coverage"
printf 'SF:src/a b.tsx\nDA:1,1\nend_of_record\nSF:/elsewhere/c.ts\nDA:1,0\nend_of_record\n' > "$project/coverage/lcov.info"
real=$(cd "$project" && pwd -P)
want=$(printf 'SF:%s/src/a b.tsx\nDA:1,1\nend_of_record\nSF:/elsewhere/c.ts\nDA:1,0\nend_of_record' "$real")
[ "$(scripts/lcov-absolute.sh "$project")" = "$want" ] || bad "lcov-absolute.sh does not print absolute source paths"
mkdir -p "$tmp/none"
if scripts/lcov-absolute.sh "$tmp/none" > /dev/null 2>&1; then bad "lcov-absolute.sh passes with no report"; fi

# 6. Build output and installed packages are not committed.
for path in web/node_modules web/dist web/coverage; do
  grep -qxF "/$path" .gitignore || bad ".gitignore lacks /$path"
done

[ "$fail" -eq 0 ] && echo "ok web: checks wired into check.sh, exact pins, nothing banned, size budget and coverage paths fail closed"
exit "$fail"
