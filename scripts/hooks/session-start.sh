#!/usr/bin/env bash
# SessionStart hook (spec 9.5): print the limit, the running total and the thresholds written in docs/budget.md.
set -uo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd -P)
budget="$root/docs/budget.md"
cat >/dev/null

if [ ! -f "$budget" ]; then
  echo "docs/budget.md is missing: create it before starting a task (spec 1.4)."
  exit 0
fi

# The running total is the fourth column of the last table row that has a number there.
total=$(awk -F'|' '
  /^\|/ && NF >= 6 {
    value = $5
    gsub(/^[ \t]+|[ \t]+$/, "", value)
    if (value ~ /^[0-9]/) total = value
  }
  END { print total }' "$budget")

limit=$(sed -n 's/^Limit: US\$\([0-9.]*\).*/\1/p' "$budget" | head -1)
echo "Budget (docs/budget.md): running total US\$${total:-unknown} of US\$${limit:-unknown}. The owner's figure for this session overrides it."
grep -m1 '^Thresholds:' "$budget" || echo "Thresholds: none written in docs/budget.md; write them before starting a task."
