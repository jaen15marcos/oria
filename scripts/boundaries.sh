#!/usr/bin/env bash
# Crate-boundary check: the "may call" column of spec 7.1.
# Usage: scripts/boundaries.sh [path/to/Cargo.toml]
# Every dependency between path crates (normal, dev or build) must be listed here.
# A crate missing from the table fails the check, so a new crate needs a decision first.
set -euo pipefail

manifest=${1:-"$(dirname "$0")/../Cargo.toml"}

allowed() {
  case "$1" in
    http) echo "admin ai apply audit auth billing employer jobs matching notify prep profile" ;;
    admin) echo "ai apply audit auth billing employer jobs matching notify prep profile" ;;
    auth) echo "notify audit" ;;
    profile) echo "ai audit" ;;
    jobs) echo "ai" ;;
    matching) echo "profile jobs ai" ;;
    apply) echo "profile jobs ai billing audit" ;;
    prep) echo "profile ai" ;;
    employer) echo "profile ai billing audit" ;;
    billing) echo "audit" ;;
    ai | notify | audit) echo "" ;;
    *) return 1 ;;
  esac
}

# One line per workspace crate: "<crate>:<path dependency> <path dependency> ...".
edges=$(cargo metadata --manifest-path "$manifest" --no-deps --format-version 1 |
  jq -r '.packages[] | "\(.name):\([.dependencies[] | select(.path != null) | .name] | unique | join(" "))"')

fail=0
count=0
while IFS=: read -r from deps; do
  count=$((count + 1))
  if ! may=$(allowed "$from"); then
    echo "FAIL $from is not in the spec 7.1 table"
    fail=1
    continue
  fi
  for dep in $deps; do
    case " $may " in
      *" $dep "*) ;;
      *)
        echo "FAIL $from may not depend on $dep (spec 7.1 allows: ${may:-nothing})"
        fail=1
        ;;
    esac
  done
done <<< "$edges"

[ "$fail" -eq 0 ] && echo "ok boundaries: $count crates within the spec 7.1 table"
exit "$fail"
