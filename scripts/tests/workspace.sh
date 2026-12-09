#!/usr/bin/env bash
# Acceptance test for M0-01: the workspace is exactly the crates of spec 7.1.
set -euo pipefail
cd "$(dirname "$0")/../.."

expected="admin ai apply audit auth billing employer http jobs matching notify prep profile"
fail=0

# `cargo tree --depth 0` prints one line per member: "<name> v<version> (<path>)".
members=$(cargo tree --workspace --locked --depth 0 --prefix none --edges normal)
actual=$(printf '%s\n' "$members" | awk 'NF { print $1 }' | sort | tr '\n' ' ' | sed 's/ $//')

if [ "$actual" != "$expected" ]; then
  echo "FAIL workspace members"
  echo "  expected: $expected"
  echo "  actual:   $actual"
  fail=1
fi

for name in $expected; do
  manifest="crates/$name/Cargo.toml"
  if ! printf '%s\n' "$members" | grep -Eq "^$name v[^ ]+ \(.*/crates/$name\)$"; then
    echo "FAIL $name is not a workspace member at crates/$name"
    fail=1
  fi
  if ! grep -A1 '^\[lints\]$' "$manifest" 2>/dev/null | grep -q '^workspace = true$'; then
    echo "FAIL $manifest does not inherit the workspace lints"
    fail=1
  fi
done

if ! grep -A1 '^\[workspace\.lints\.rust\]$' Cargo.toml 2>/dev/null | grep -q '^unsafe_code = "forbid"$'; then
  echo "FAIL Cargo.toml does not forbid unsafe code workspace-wide"
  fail=1
fi

[ "$fail" -eq 0 ] && echo "ok workspace: 13 crates, lints inherited, unsafe forbidden"
exit "$fail"
