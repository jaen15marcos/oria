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

# "<path>\t<line>" for every added line. Paths come from NUL-separated lists and line numbers
# from hunk headers of one file at a time, so nothing depends on how git prints or quotes paths.
# Settings that change which paths match or how hunks are cut are overridden, not trusted.
unset GIT_LITERAL_PATHSPECS GIT_GLOB_PATHSPECS GIT_NOGLOB_PATHSPECS GIT_ICASE_PATHSPECS
tab=$(printf '\t')
newline='
'
changed=""
add_lines() { # <path> <awk program printing line numbers> <awk input on stdin>
  case "$1" in
    *"$tab"* | *"$newline"*)
      echo "FAIL coverage: unsupported path (tab or newline in the name): $1"
      exit 1
      ;;
  esac
  changed+=$(P=$1 awk "$2")$newline
}
while IFS= read -r -d '' path; do
  add_lines "$path" '
    /^@@ / {
      split(substr($3, 2), span, ",")
      n = (span[2] == "") ? 1 : span[2]
      for (i = 0; i < n; i++) print ENVIRON["P"] "\t" span[1] + i
    }' < <(GIT_LITERAL_PATHSPECS=1 git diff --no-color --no-ext-diff --no-textconv -U0 --inter-hunk-context=0 "$from" -- "$path")
done < <(git diff --name-only -z --diff-filter=d "$from" -- '*.rs')
while IFS= read -r -d '' path; do
  add_lines "$path" '{ print ENVIRON["P"] "\t" NR }' < "$path"
done < <(git ls-files -z --others --exclude-standard -- '*.rs')
changed=$(printf '%s' "$changed" | awk 'NF')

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
  /^SF:/ { files++; file = substr($0, 4); if (index(file, root) == 1) file = substr(file, length(root) + 1); next }
  /^DA:/ {
    split(substr($0, 4), da, ",")
    key = file ":" da[1]
    if (!(key in changed)) next
    total++
    if (da[2] > 0) covered++; else missed[++misses] = key
  }
  END {
    if (files == 0) { print "FAIL coverage: the report lists no source files"; exit 1 }
    if (total == 0) { print "ok coverage: no changed executable lines since " base; exit 0 }
    summary = sprintf("%d of %d changed executable lines covered (%d%%, minimum %d%%)", covered, total, covered * 100 / total, minimum)
    if (covered * 100 >= minimum * total) { print "ok coverage: " summary; exit 0 }
    print "FAIL coverage: " summary
    for (i = 1; i <= misses; i++) print "  not covered: " missed[i]
    exit 1
  }' <(printf '%s\n' "$changed") <(printf '%s\n' "$lcov")
