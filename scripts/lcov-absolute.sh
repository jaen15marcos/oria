#!/usr/bin/env bash
# Prints <dir>/coverage/lcov.info with every source file named by absolute path, which is
# what scripts/coverage-changed.sh expects. Vitest names files relative to its project.
# Usage: scripts/lcov-absolute.sh <project directory>
set -euo pipefail

dir=$(cd "$1" && pwd -P)
report="$dir/coverage/lcov.info"
if [ ! -s "$report" ]; then
  echo "FAIL lcov: no report at $report (run the tests with coverage first)" >&2
  exit 1
fi
# The directory reaches awk through the environment: awk rewrites backslashes in -v values.
DIR=$dir awk '
  /^SF:\// { print; next }
  /^SF:/ { print "SF:" ENVIRON["DIR"] "/" substr($0, 4); next }
  { print }' "$report"
