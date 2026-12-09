#!/usr/bin/env bash
# SessionStart hook (spec 9.5): print the running total from docs/budget.md and the stop thresholds.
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

echo "Budget (docs/budget.md): running total US\$${total:-unknown} of US\$100. The owner's figure for this session overrides it."
echo "Thresholds (spec 1.4): at US\$70 switch the main session to Opus 5.5; at US\$90 start no new task; at US\$95 stop building and write docs/HANDOFF.md."
