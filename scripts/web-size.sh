#!/usr/bin/env bash
# Performance budget of spec 7.9: under 200 KB of compressed JavaScript on first load.
# Counts every JavaScript file of the build, which is the first load until routes are split;
# that over-counts later and never under-counts.
# Usage: scripts/web-size.sh <build directory>
set -euo pipefail

dist=$1
budget=$((200 * 1024))
total=0
files=0
while IFS= read -r -d '' file; do
  size=$(gzip -9 -c "$file" | wc -c)
  total=$((total + size))
  files=$((files + 1))
done < <(find "$dist" -type f -name '*.js' -print0 2> /dev/null)

if [ "$files" -eq 0 ]; then
  echo "FAIL size: no JavaScript found in $dist (was the build run?)"
  exit 1
fi
if [ "$total" -ge "$budget" ]; then
  echo "FAIL size: $total bytes of compressed JavaScript in $files files, budget $budget"
  exit 1
fi
echo "ok size: $total bytes of compressed JavaScript in $files files (budget $budget)"
