#!/usr/bin/env bash
# Coverage on changed lines (spec 7.11): at least 80% of the executable Rust lines added
# since the merge base with <base> must be hit by a test.
# Usage: scripts/coverage-changed.sh <base ref> <command that prints an lcov report>...
# The report command runs only when Rust lines changed; if it fails, so does the check.
# Counts committed, uncommitted and untracked changes. Lines the compiler does not
# instrument (comments, declarations) have no entry in the report and are not counted.
set -euo pipefail

base=$1
shift
minimum=80

if ! from=$(git merge-base "$base" HEAD 2> /dev/null); then
  echo "FAIL coverage: cannot find base '$base' (set COVERAGE_BASE, or fetch full history)"
  exit 1
fi
root=$(git rev-parse --show-toplevel)
cd "$root"

# "<path>\t<line>" for every added line.
changed=$(
  git -c core.quotepath=off diff --no-color --no-ext-diff -U0 "$from" -- '*.rs' | awk '
    /^\+\+\+ / { path = ($2 == "/dev/null") ? "" : substr($0, 7); next }
    /^@@ / && path != "" {
      split(substr($3, 2), span, ",")
      n = (span[2] == "") ? 1 : span[2]
      for (i = 0; i < n; i++) print path "\t" span[1] + i
    }'
  git -c core.quotepath=off ls-files --others --exclude-standard -- '*.rs' | while IFS= read -r path; do
    awk -v path="$path" '{ print path "\t" NR }' "$path"
  done
)

if [ -z "$changed" ]; then
  echo "ok coverage: no changed lines since $base"
  exit 0
fi

if ! lcov=$("$@"); then
  echo "FAIL coverage: no coverage report ($* failed)"
  exit 1
fi

awk -F '\t' -v root="$root/" -v minimum="$minimum" -v base="$base" '
  NR == FNR { changed[$1 ":" $2] = 1; next }
  /^SF:/ { file = substr($0, 4); if (index(file, root) == 1) file = substr(file, length(root) + 1); next }
  /^DA:/ {
    split(substr($0, 4), da, ",")
    key = file ":" da[1]
    if (!(key in changed)) next
    total++
    if (da[2] > 0) covered++; else missed[++misses] = key
  }
  END {
    if (total == 0) { print "ok coverage: no changed executable lines since " base; exit 0 }
    summary = sprintf("%d of %d changed executable lines covered (%d%%, minimum %d%%)", covered, total, covered * 100 / total, minimum)
    if (covered * 100 >= minimum * total) { print "ok coverage: " summary; exit 0 }
    print "FAIL coverage: " summary
    for (i = 1; i <= misses; i++) print "  not covered: " missed[i]
    exit 1
  }' <(printf '%s\n' "$changed") <(printf '%s\n' "$lcov")
