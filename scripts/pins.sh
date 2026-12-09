#!/usr/bin/env bash
# Dependency pins (spec 8): every registry dependency of a workspace crate is pinned with "="
# to the version the spec's Rust list gives. A crate that is not in the list fails, so a new
# dependency needs a decision first.
# Usage: scripts/pins.sh [path/to/Cargo.toml] [path/to/BUILD_SPEC.md]
set -euo pipefail

root="$(dirname "$0")/.."
manifest=${1:-"$root/Cargo.toml"}
spec=${2:-"$root/docs/BUILD_SPEC.md"}

# The one line of section 8 that lists the Rust crates as `name version`.
list=$(grep -F '**Rust:**' "$spec" || true)
if [ "$(printf '%s' "$list" | grep -c .)" -ne 1 ]; then
  echo "FAIL pins: expected exactly one '**Rust:**' line in $spec"
  exit 1
fi

# One line per registry dependency: "<name> <requirement>".
deps=$(cargo metadata --manifest-path "$manifest" --no-deps --format-version 1 |
  jq -r '.packages[].dependencies[] | select(.path == null) | "\(.name) \(.req)"' | sort -u)

fail=0
count=0
while read -r name req; do
  [ -n "$name" ] || continue
  count=$((count + 1))
  case "$req" in
    =[0-9]*) ;;
    *)
      echo "FAIL pins: $name is '$req', not pinned with '='"
      fail=1
      continue
      ;;
  esac
  if ! printf '%s\n' "$list" | grep -qF -- "\`$name ${req#=}\`"; then
    echo "FAIL pins: $name ${req#=} is not in the Rust list of spec section 8"
    fail=1
  fi
done <<< "$deps"

[ "$fail" -eq 0 ] && echo "ok pins: $count registry dependencies pinned to spec section 8"
exit "$fail"
