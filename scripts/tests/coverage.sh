#!/usr/bin/env bash
# Acceptance test for M0-02: scripts/coverage-changed.sh enforces 80% coverage on changed lines.
set -euo pipefail
cd "$(dirname "$0")/../.."

check="$PWD/scripts/coverage-changed.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/coverage.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0

# The checkout path contains a backslash and a space on purpose.
repo="$tmp/re\\po dir"
mkdir -p "$repo/src"
cd "$repo"
git init -q -b main
git config user.email test@example.invalid
git config user.name test
git config commit.gpgsign false
# A developer setting that changes how git prints paths must not switch the check off.
git config diff.noprefix true
git config diff.interHunkContext 100
printf 'old 1\nold 2\n' > "src/my lib.rs"
# Repository files that change what git lists or diffs must not switch the check off either.
printf '*.rs -diff\n' > .gitattributes
printf 'extra file.rs\n' > .gitignore
git add . && git commit -q -m base
git branch base
# Paths contain a space on purpose. Ten changed lines in a tracked file (lines 3-12), five in an untracked one (lines 1-5).
for i in 1 2 3 4 5 6 7 8 9 10; do echo "new $i" >> "src/my lib.rs"; done
for i in 1 2 3 4 5; do echo "fresh $i" >> "src/extra file.rs"; done
root=$(git rev-parse --show-toplevel)

# report <file> <hits for lib.rs lines 3-12> <hits for extra.rs lines 1-5>; line 1 of lib.rs is old and unhit.
report() {
  local out=$1 n
  {
    echo "SF:$root/src/my lib.rs"
    echo "DA:1,0"
    n=3
    for hit in $2; do echo "DA:$n,$hit"; n=$((n + 1)); done
    echo "end_of_record"
    echo "SF:$root/src/extra file.rs"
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
: > "$tmp/empty.info"
expect pass "all changed lines covered" "15 of 15" "$tmp/full.info" base

# 12 of 15 is exactly 80%.
report "$tmp/edge.info" "1 1 1 1 1 1 1 1 1 0" "1 1 1 0 0"
expect pass "exactly 80%" "12 of 15" "$tmp/edge.info" base

# 11 of 15 is 73%.
report "$tmp/low.info" "1 1 1 1 1 1 1 1 0 0" "1 1 1 0 0"
expect fail "below 80%" "11 of 15" "$tmp/low.info" base
expect fail "uncovered lines are listed" "src/my lib.rs:11" "$tmp/low.info" base
GIT_LITERAL_PATHSPECS=1 expect fail "pathspec settings in the environment" "11 of 15" "$tmp/low.info" base

# Only the untracked file is uncovered: 10 of 15, so untracked files count.
report "$tmp/untracked.info" "1 1 1 1 1 1 1 1 1 1" "0 0 0 0 0"
expect fail "untracked file counts" "src/extra file.rs:1" "$tmp/untracked.info" base

expect fail "missing report" "no coverage report" "$tmp/absent.info" base
expect fail "unknown base" "cannot find base" "$tmp/full.info" no-such-ref
expect fail "report with no files" "lists no source files" "$tmp/empty.info" base

# A path the line format cannot carry fails closed instead of being dropped.
{ cat "$tmp/full.info"; printf 'SF:%s/src/tab\tname.rs\nDA:1,1\nend_of_record\n' "$root"; } > "$tmp/tab.info"
expect fail "path with a tab" "unsupported path" "$tmp/tab.info" base

# The ignored file is committed too, so nothing on disk differs from HEAD.
git add -f . && git commit -q -m change
# The report file does not exist: passing proves the report command is not run when nothing changed.
expect pass "nothing changed" "no changed lines" "$tmp/absent.info" HEAD

# The front end (M0-04): with COVERAGE_SUFFIXES the same check measures TypeScript files.
mkdir -p web/src web/node_modules/dep
printf 'export const a = 1;\nexport const b = 2;\n' > web/src/view.tsx
printf 'export {};\n' > web/node_modules/dep/index.ts
{ echo "SF:$root/web/src/view.tsx"; echo "DA:1,1"; echo "DA:2,0"; echo "end_of_record"; } > "$tmp/tsx-low.info"
{ echo "SF:$root/web/src/view.tsx"; echo "DA:1,1"; echo "DA:2,1"; echo "end_of_record"; } > "$tmp/tsx-full.info"
# Without the setting only Rust counts, and no Rust file changed: the report is not asked for.
expect pass "a changed tsx file is not the Rust run's business" "no changed lines" "$tmp/absent.info" HEAD
COVERAGE_SUFFIXES="ts tsx" expect fail "untested tsx line" "web/src/view.tsx:2" "$tmp/tsx-low.info" HEAD
COVERAGE_SUFFIXES="ts tsx" expect pass "tested tsx lines" "2 of 2" "$tmp/tsx-full.info" HEAD
COVERAGE_SUFFIXES="ts tsx" expect fail "a changed tsx file needs a report" "no coverage report" "$tmp/absent.info" HEAD
COVERAGE_SUFFIXES="ts *" expect fail "suffixes are not patterns" "COVERAGE_SUFFIXES" "$tmp/tsx-full.info" HEAD
# Installed packages are not our source: with only those on disk, nothing changed.
rm web/src/view.tsx
COVERAGE_SUFFIXES="ts tsx" expect pass "node_modules is skipped" "no changed lines" "$tmp/absent.info" HEAD
rm -r web

# Two uncovered changed lines far apart, every line between them covered and unchanged:
# the unchanged lines must not be counted, whatever hunk-merging the developer has configured.
sed -i.bak -e '1s/.*/changed first/' -e '12s/.*/changed last/' "src/my lib.rs" && rm "src/my lib.rs.bak"
# A NUL byte must not make the comparison treat the file as binary and report no changes.
printf '// \0\n' >> "src/my lib.rs"
{
  echo "SF:$root/src/my lib.rs"
  for n in 1 2 3 4 5 6 7 8 9 10 11 12; do
    case $n in 1 | 12) echo "DA:$n,0" ;; *) echo "DA:$n,1" ;; esac
  done
  echo "end_of_record"
} > "$tmp/apart.info"
expect fail "unchanged lines between hunks are not counted" "0 of 2" "$tmp/apart.info" HEAD

[ "$fail" -eq 0 ] && echo "ok coverage: 80% floor on changed lines, Rust and TypeScript, untracked files counted, fails closed"
exit "$fail"
