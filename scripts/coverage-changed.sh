#!/usr/bin/env bash
# Coverage on changed lines (spec 7.11): at least 80% of the executable lines added
# since the merge base with <base> must be hit by a test.
# Usage: scripts/coverage-changed.sh <base ref> <command that prints an lcov report>...
# COVERAGE_SUFFIXES (default "rs") names the source files the report covers, for example
# "ts tsx" for the front end. The report must name its files by absolute path.
#
# Counts committed, uncommitted, untracked and ignored changes. Lines the compiler does not
# instrument (comments, declarations) have no entry in the report and are not counted.
#
# Git is asked only for stored file contents, never for a list of changes or a diff, so no
# git setting, attribute or ignore rule can hide a change. The files checked are the ones
# the coverage report names; each is compared with its content at the base by `diff`.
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

names=()
# read, not word splitting: a suffix must never be expanded as a file pattern.
read -ra suffixes <<< "${COVERAGE_SUFFIXES:-rs}"
for suffix in "${suffixes[@]}"; do
  case "$suffix" in
    *[!a-z]*)
      echo "FAIL coverage: COVERAGE_SUFFIXES takes file suffixes in lower-case letters, got '$suffix'"
      exit 1
      ;;
  esac
  [ "${#names[@]}" -eq 0 ] || names+=(-o)
  names+=(-name "*.$suffix")
done

# The report cannot be built for a workspace with no executable code, so it is built only
# when some source file on disk differs from the base. Build output and installed packages
# are skipped; anything else that differs, tracked or not, makes the report necessary.
differs=0
while IFS= read -r -d '' path; do
  path=${path#./}
  if [ "$(git hash-object --no-filters -- "$path")" != "$(git rev-parse --quiet --verify "$from:$path" || true)" ]; then
    differs=1
    break
  fi
done < <(find . \( -path ./.git -o -path ./target -o -path ./.tools -o -name node_modules \) -prune -o -type f \( "${names[@]}" \) -print0)

if [ "$differs" -eq 0 ]; then
  echo "ok coverage: no changed lines since $base"
  exit 0
fi

if ! lcov=$("$@"); then
  echo "FAIL coverage: no coverage report ($* failed)"
  exit 1
fi

# "<file as the report names it>\t<line>" for every added or changed line of every file in the report.
# Values reach awk through the environment: awk rewrites backslashes in -v assignments.
old=$(mktemp "${TMPDIR:-/tmp}/coverage-base.XXXXXX")
trap 'rm -f "$old"' EXIT
tab=$(printf '\t')
changed=""
files=0
while IFS= read -r file; do
  case "$file" in
    "$root"/*) path=${file#"$root"/} ;;
    *) continue ;; # outside the repository: not ours to measure
  esac
  files=$((files + 1))
  case "$path" in
    *"$tab"*)
      echo "FAIL coverage: unsupported path (tab in the name): $path"
      exit 1
      ;;
  esac
  if git cat-file -e "$from:$path" 2> /dev/null; then
    # Normal diff format: "<old range><a|c|d><new range>"; a and c carry new lines.
    git cat-file blob "$from:$path" > "$old"
    status=0
    hunks=$(LC_ALL=C diff -a "$old" "$path") || status=$?
    if [ "$status" -gt 1 ]; then
      echo "FAIL coverage: cannot compare $path with $base"
      exit 1
    fi
    lines=$(printf '%s\n' "$hunks" | P=$file awk '
      /^[0-9,]+[ac][0-9,]+$/ {
        sub(/^[0-9,]+[ac]/, "")
        split($0, span, ",")
        last = (span[2] == "") ? span[1] : span[2]
        for (n = span[1]; n <= last; n++) print ENVIRON["P"] "\t" n
      }')
  else
    lines=$(P=$file awk '{ print ENVIRON["P"] "\t" NR }' "$path")
  fi
  [ -z "$lines" ] || changed+="$lines"$'\n'
done < <(printf '%s\n' "$lcov" | sed -n 's/^SF://p')

if [ "$files" -eq 0 ]; then
  echo "FAIL coverage: the report lists no source files"
  exit 1
fi

BASE=$base awk -F '\t' -v minimum="$minimum" '
  NR == FNR { changed[$1 ":" $2] = 1; next }
  /^SF:/ { file = substr($0, 4); next }
  /^DA:/ {
    split(substr($0, 4), da, ",")
    key = file ":" da[1]
    if (!(key in changed)) next
    total++
    if (da[2] > 0) covered++; else missed[++misses] = key
  }
  END {
    if (total == 0) { print "ok coverage: no changed executable lines since " ENVIRON["BASE"]; exit 0 }
    summary = sprintf("%d of %d changed executable lines covered (%d%%, minimum %d%%)", covered, total, covered * 100 / total, minimum)
    if (covered * 100 >= minimum * total) { print "ok coverage: " summary; exit 0 }
    print "FAIL coverage: " summary
    for (i = 1; i <= misses; i++) print "  not covered: " missed[i]
    exit 1
  }' <(printf '%s' "$changed") <(printf '%s\n' "$lcov")
