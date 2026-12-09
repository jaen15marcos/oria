#!/usr/bin/env bash
# Acceptance test for M0-02: scripts/coverage-changed.sh enforces 80% coverage on changed lines.
set -euo pipefail
cd "$(dirname "$0")/../.."

check="$PWD/scripts/coverage-changed.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/coverage.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0

repo="$tmp/repo"
mkdir -p "$repo/src"
cd "$repo"
git init -q -b main
git config user.email test@example.invalid
git config user.name test
git config commit.gpgsign false
printf 'old 1\nold 2\n' > src/lib.rs
git add . && git commit -q -m base
git branch base
# Ten changed lines in a tracked file (lines 3-12), five in an untracked one (lines 1-5).
for i in 1 2 3 4 5 6 7 8 9 10; do echo "new $i" >> src/lib.rs; done
for i in 1 2 3 4 5; do echo "fresh $i" >> src/extra.rs; done
root=$(git rev-parse --show-toplevel)

# report <file> <hits for lib.rs lines 3-12> <hits for extra.rs lines 1-5>; line 1 of lib.rs is old and unhit.
report() {
  local out=$1 n
  {
    echo "SF:$root/src/lib.rs"
    echo "DA:1,0"
    n=3
    for hit in $2; do echo "DA:$n,$hit"; n=$((n + 1)); done
    echo "end_of_record"
    echo "SF:$root/src/extra.rs"
    n=1
    for hit in $3; do echo "DA:$n,$hit"; n=$((n + 1)); done
    echo "end_of_record"
  } > "$out"
}

# expect <pass|fail> <label> <text the output must contain> <report file> <base>
expect() {
  local want=$1 label=$2 text=$3 out got=pass
  out=$("$check" "$5" cat "$4" 2>&1) || got=fail
  if [ "$got" != "$want" ]; then
    echo "FAIL $label: expected $want, got $got"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  elif ! printf '%s\n' "$out" | grep -qF -- "$text"; then
    echo "FAIL $label: output lacks '$text'"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}

report "$tmp/full.info" "1 1 1 1 1 1 1 1 1 1" "1 1 1 1 1"
expect pass "all changed lines covered" "15 of 15" "$tmp/full.info" base

# 12 of 15 is exactly 80%.
report "$tmp/edge.info" "1 1 1 1 1 1 1 1 1 0" "1 1 1 0 0"
expect pass "exactly 80%" "12 of 15" "$tmp/edge.info" base

# 11 of 15 is 73%.
report "$tmp/low.info" "1 1 1 1 1 1 1 1 0 0" "1 1 1 0 0"
expect fail "below 80%" "11 of 15" "$tmp/low.info" base
expect fail "uncovered lines are listed" "src/lib.rs:11" "$tmp/low.info" base

# Only the untracked file is uncovered: 10 of 15, so untracked files count.
report "$tmp/untracked.info" "1 1 1 1 1 1 1 1 1 1" "0 0 0 0 0"
expect fail "untracked file counts" "src/extra.rs:1" "$tmp/untracked.info" base

expect fail "missing report" "no coverage report" "$tmp/absent.info" base
expect fail "unknown base" "cannot find base" "$tmp/full.info" no-such-ref

git add . && git commit -q -m change
expect pass "nothing changed" "no changed lines" "$tmp/low.info" HEAD

[ "$fail" -eq 0 ] && echo "ok coverage: 80% floor on changed lines, untracked files counted, fails closed"
exit "$fail"
