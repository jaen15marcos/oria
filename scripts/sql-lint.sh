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
