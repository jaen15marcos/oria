#!/usr/bin/env bash
# Acceptance test for M0-02: scripts/boundaries.sh enforces the "may call" column of spec 7.1.
set -euo pipefail
cd "$(dirname "$0")/../.."

check="$PWD/scripts/boundaries.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/boundaries.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0

# fixture <dir> <crate>[:<section>:<dep>]... builds a workspace of empty crates with the given path edges.
fixture() {
  local dir="$tmp/$1" spec name
  shift
  mkdir -p "$dir"
  printf '[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n' > "$dir/Cargo.toml"
  for spec in "$@"; do
    name=${spec%%:*}
    if [ ! -d "$dir/crates/$name" ]; then
      mkdir -p "$dir/crates/$name/src"
      : > "$dir/crates/$name/src/lib.rs"
      printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2024"\n' "$name" > "$dir/crates/$name/Cargo.toml"
    fi
    if [ "$spec" != "$name" ]; then
      local rest=${spec#*:}
      printf '\n[%s.%s]\npath = "../%s"\n' "${rest%%:*}" "${rest#*:}" "${rest#*:}" >> "$dir/crates/$name/Cargo.toml"
    fi
  done
}

# expect <pass|fail> <label> <manifest> [<text the output must contain>]
expect() {
  local want=$1 label=$2 manifest=$3 text=${4:-} out got=pass
  out=$("$check" "$manifest" 2>&1) || got=fail
  if [ "$got" != "$want" ]; then
    echo "FAIL $label: expected $want, got $got"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  elif [ -n "$text" ] && ! printf '%s\n' "$out" | grep -qF -- "$text"; then
    echo "FAIL $label: output lacks '$text'"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}

fixture allowed ai audit profile:dependencies:ai profile:dependencies:audit http:dependencies:profile
expect pass "allowed edges" "$tmp/allowed/Cargo.toml"

fixture forbidden ai:dependencies:profile profile
expect fail "forbidden edge" "$tmp/forbidden/Cargo.toml" "ai may not depend on profile"

fixture devdep audit:dev-dependencies:billing billing
expect fail "forbidden dev-dependency" "$tmp/devdep/Cargo.toml" "audit may not depend on billing"

fixture onhttp http admin:dependencies:http
expect fail "admin depends on http" "$tmp/onhttp/Cargo.toml" "admin may not depend on http"

fixture unknown ai extra
expect fail "crate outside the table" "$tmp/unknown/Cargo.toml" "extra is not in the spec 7.1 table"

expect pass "real workspace" "$PWD/Cargo.toml"

[ "$fail" -eq 0 ] && echo "ok boundaries: allowed edges pass; forbidden, dev and unknown edges fail"
exit "$fail"
