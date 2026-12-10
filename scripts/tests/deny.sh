#!/usr/bin/env bash
# Acceptance test for M0-02: deny.toml rejects a crate on the spec 8 "Do not add" list.
set -euo pipefail
cd "$(dirname "$0")/../.."

config="$PWD/deny.toml"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/deny.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0

# A local stand-in with a banned name: the ban is by name, so no download is needed.
mkdir -p "$tmp/app/src" "$tmp/docx-rs/src"
: > "$tmp/app/src/lib.rs"
: > "$tmp/docx-rs/src/lib.rs"
printf '[package]\nname = "docx-rs"\nversion = "0.1.0"\nedition = "2024"\npublish = false\n' > "$tmp/docx-rs/Cargo.toml"
printf '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2024"\npublish = false\n\n[dependencies]\ndocx-rs = { path = "../docx-rs" }\n' > "$tmp/app/Cargo.toml"
cargo generate-lockfile --quiet --offline --manifest-path "$tmp/app/Cargo.toml"

if out=$(cargo deny --manifest-path "$tmp/app/Cargo.toml" --config "$config" check bans 2>&1); then
  echo "FAIL deny.toml accepted the banned crate docx-rs"
  fail=1
elif ! printf '%s\n' "$out" | grep -q 'docx-rs'; then
  echo "FAIL the rejection does not name docx-rs"
  printf '%s\n' "$out" | sed 's/^/  /'
  fail=1
fi

if ! out=$(cargo deny --locked --config "$config" check bans licenses sources 2>&1); then
  echo "FAIL deny.toml rejects the real workspace"
  printf '%s\n' "$out" | sed 's/^/  /'
  fail=1
fi

[ "$fail" -eq 0 ] && echo "ok deny: banned crate rejected, real workspace accepted"
exit "$fail"
