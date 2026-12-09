#!/usr/bin/env bash
# SQL injection (spec 11): SQL is a string literal written at the call, values are bound.
# sqlx 0.9 already refuses any SQL that is not `&'static str`; this lint closes what that leaves
# open. The rules are in docs/tasks/M0-08.md and scripts/sql-lint.awk.
# Usage: scripts/sql-lint.sh [workspace root]
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=${1:-"$here/.."}
fail=0

# A renamed dependency would let code reach sqlx under a name the rules do not look for.
metadata=$(cargo metadata --manifest-path "$root/Cargo.toml" --no-deps --format-version 1)
renamed=$(printf '%s' "$metadata" |
  jq -r '.packages[] | .name as $crate | .dependencies[] | select(.name == "sqlx" and .rename != null) | "\($crate) renames sqlx to \(.rename)"')
if [ -n "$renamed" ]; then
  printf 'FAIL sql-lint: %s\n' "$renamed"
  fail=1
fi

# A target may name any file as its source; only .rs files under crates/ are read here.
outside=$(printf '%s' "$metadata" |
  jq -r '(.workspace_root + "/crates/") as $crates | .packages[] | .name as $crate | .targets[] |
    select((.src_path | startswith($crates) and endswith(".rs") and (contains("/../") | not)) | not) | "\($crate): the target \(.name) is not a .rs file under crates/"')
if [ -n "$outside" ]; then
  printf 'FAIL sql-lint: %s\n' "$outside"
  fail=1
fi

# Code that writes code: a procedural macro or a build script can put a query together from parts,
# or write a file, that no rule here sees.
writers=$(printf '%s' "$metadata" |
  jq -r '.packages[] | .name as $crate | .targets[] | select(.kind | any(. == "proc-macro" or . == "custom-build")) |
    "\($crate): the target \(.name) is a procedural macro or a build script: this lint cannot read what it writes"')
if [ -n "$writers" ]; then
  printf 'FAIL sql-lint: %s\n' "$writers"
  fail=1
fi

# A path dependency that is not a workspace member is compiled but is in no list above.
strangers=$(printf '%s' "$metadata" |
  jq -r '[.packages[].manifest_path | rtrimstr("/Cargo.toml")] as $members | .packages[] | .name as $crate | .dependencies[] |
    select(.path != null and (.path as $path | $members | index($path) | not)) | "\($crate) depends on \(.name) by a path that is not a workspace member"')
if [ -n "$strangers" ]; then
  printf 'FAIL sql-lint: %s\n' "$strangers"
  fail=1
fi

# A patched or replaced dependency is code under a name the registry does not vouch for, and TOML
# has many spellings for one (a table, a dotted key, a quoted or escaped key). So the root manifest
# is held to what it may be: `[workspace]` tables and nothing before the first of them.
strays=$(awk '
  /^[ \t]*(#.*)?$/ { next }
  /^[ \t]*\[/ { seen = 1; if ($0 !~ /^\[workspace(\.[A-Za-z0-9_-]+)*\][ \t]*(#.*)?$/) print NR; next }
  !seen { print NR }
' "$root/Cargo.toml")
for line in $strays; do
  echo "FAIL sql-lint: Cargo.toml:$line: the root manifest holds only [workspace] tables (a patch or a replacement, under any spelling, swaps the code of a dependency)"
  fail=1
done

# Cargo's own configuration can patch a dependency too, or override one with `paths`.
for config in "$root/.cargo/config" "$root/.cargo/config.toml"; do
  if [ -e "$config" ] || [ -L "$config" ]; then
    echo "FAIL sql-lint: ${config#"$root/"}: a cargo configuration file in the repository can patch or override a dependency"
    fail=1
  fi
done

# A symbolic link could point at code outside the files read here.
if [ -n "$(find "$root/crates" -type l -print -quit)" ]; then
  echo "FAIL sql-lint: a symbolic link under crates/"
  fail=1
fi

count=0
while IFS= read -r -d '' file; do
  count=$((count + 1))
  # awk reads a line only up to a NUL byte, and Rust allows one in a comment or a string.
  if ! tr -d '\000' < "$file" | cmp -s - "$file"; then
    echo "FAIL sql-lint: ${file#"$root/"}: a NUL byte: the file cannot be read as code"
    fail=1
    continue
  fi
  LABEL=${file#"$root/"} LC_ALL=C awk -f "$here/sql-lint.awk" < "$file" || fail=1
done < <(find "$root/crates" -type f -iname '*.rs' -print0)

if [ "$count" -eq 0 ]; then
  echo "FAIL sql-lint: no .rs file under $root/crates"
  fail=1
fi

[ "$fail" -eq 0 ] && echo "ok sql-lint: $count files, every query is a string literal"
exit "$fail"
