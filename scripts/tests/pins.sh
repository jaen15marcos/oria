#!/usr/bin/env bash
# Acceptance test for M0-05: scripts/pins.sh holds every Rust dependency to spec section 8.
set -euo pipefail
cd "$(dirname "$0")/../.."

check="$PWD/scripts/pins.sh"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/pins.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0

printf 'Text.\n\n**Rust:** `serde 1.0.230`, `tokio 1.54.1`. Tests: `insta 1.49.0`.\n\n**TypeScript:** `left-pad 1.3.0`.\n' > "$tmp/spec.md"
printf 'No list here.\n' > "$tmp/no-list.md"
printf '**Rust:** `serde 1.0.230`.\n**Rust:** `serde 1.0.1`.\n' > "$tmp/two-lists.md"

# fixture <dir> <dependency line>... builds a one-crate workspace with those dependencies.
fixture() {
  local dir="$tmp/$1"
  shift
  mkdir -p "$dir/crates/one/src"
  : > "$dir/crates/one/src/lib.rs"
  printf '[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n' > "$dir/Cargo.toml"
  {
    printf '[package]\nname = "one"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n'
    printf '%s\n' "$@"
  } > "$dir/crates/one/Cargo.toml"
}

# expect <pass|fail> <label> <manifest> <spec> [<text the output must contain>]
expect() {
  local want=$1 label=$2 manifest=$3 spec=$4 text=${5:-} out got=pass
  out=$("$check" "$manifest" "$spec" 2>&1) || got=fail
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

fixture pinned 'serde = "=1.0.230"' 'tokio = { version = "=1.54.1", features = ["rt"] }'
expect pass "pinned to the list" "$tmp/pinned/Cargo.toml" "$tmp/spec.md" "ok pins: 2 registry dependencies"

fixture none
expect pass "no dependencies" "$tmp/none/Cargo.toml" "$tmp/spec.md" "ok pins: 0 registry dependencies"

fixture caret 'serde = "1.0.230"'
expect fail "a caret requirement" "$tmp/caret/Cargo.toml" "$tmp/spec.md" "serde is '^1.0.230', not pinned"

fixture star 'serde = "*"'
expect fail "a wildcard" "$tmp/star/Cargo.toml" "$tmp/spec.md" "not pinned"

fixture range 'serde = ">=1.0.230"'
expect fail "a range" "$tmp/range/Cargo.toml" "$tmp/spec.md" "not pinned"

fixture other-version 'serde = "=1.0.229"'
expect fail "a version the spec does not give" "$tmp/other-version/Cargo.toml" "$tmp/spec.md" "serde 1.0.229 is not in the Rust list"

fixture prefix-version 'serde = "=1.0.23"'
expect fail "a version that is a prefix of the spec's" "$tmp/prefix-version/Cargo.toml" "$tmp/spec.md" "serde 1.0.23 is not in the Rust list"

fixture unlisted 'left-pad = "=1.3.0"'
expect fail "a crate only in the TypeScript list" "$tmp/unlisted/Cargo.toml" "$tmp/spec.md" "left-pad 1.3.0 is not in the Rust list"

fixture dev 'serde = "=1.0.230"'
printf '\n[dev-dependencies]\ninsta = "1"\n' >> "$tmp/dev/crates/one/Cargo.toml"
expect fail "an unpinned test dependency" "$tmp/dev/Cargo.toml" "$tmp/spec.md" "insta is '^1', not pinned"

expect fail "a spec without the list" "$tmp/pinned/Cargo.toml" "$tmp/no-list.md" "expected exactly one"
expect fail "a spec with two lists" "$tmp/pinned/Cargo.toml" "$tmp/two-lists.md" "expected exactly one"
expect fail "a manifest that does not exist" "$tmp/absent/Cargo.toml" "$tmp/spec.md"

# The repository itself.
out=$("$check" 2>&1) || { echo "FAIL the repository's own dependencies"; printf '%s\n' "$out" | sed 's/^/  /'; fail=1; }

[ "$fail" -eq 0 ] && echo "ok pins: the check holds dependencies to spec section 8"
exit "$fail"
