#!/usr/bin/env bash
# Acceptance test for M0-07 (the owner's answer to docs/decisions/LOG.md #30): the clippy
# lists in clippy.toml refuse the three ways sqlx offers to use built text as SQL, and accept
# a query that is a string literal. A crate is made for each case; its dependencies are the
# workspace's own (same lockfile), built once into target/clippy-sql.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD

tmp=$(mktemp -d "${TMPDIR:-/tmp}/clippy-sql.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0

sqlx=$(grep -E '^sqlx = ' Cargo.toml)
if [ "$(printf '%s' "$sqlx" | grep -c .)" -ne 1 ]; then
  echo "FAIL clippy-sql: expected one sqlx line in Cargo.toml"
  exit 1
fi
mkdir "$tmp/src"
cat > "$tmp/Cargo.toml" << EOF
[package]
name = "clippy-sql-case"
version = "0.0.0"
edition = "2024"
publish = false

[workspace]

[dependencies]
$sqlx
EOF
cp Cargo.lock "$tmp/Cargo.lock"

# lint <source> prints what clippy says about a crate with that source, using the repository's
# clippy.toml, and returns clippy's exit status.
lint() {
  printf '%s\n' "$1" > "$tmp/src/lib.rs"
  CLIPPY_CONF_DIR=$root CARGO_TARGET_DIR=$root/target/clippy-sql \
    cargo clippy --offline --quiet --manifest-path "$tmp/Cargo.toml" -- -D warnings 2>&1
}

# refused <label> <the lint that must fire> <the name it must report> <source>
refused() {
  local label=$1 lint=$2 name=$3 out status=0
  out=$(lint "$4") || status=$?
  if [ "$status" -eq 0 ]; then
    echo "FAIL clippy-sql: $label was accepted"
    fail=1
  elif ! printf '%s\n' "$out" | grep -qF "clippy::$lint" || ! printf '%s\n' "$out" | grep -qF "\`$name\`"; then
    echo "FAIL clippy-sql: $label was refused, but not by clippy::$lint naming $name:"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}

status=0
out=$(lint 'pub fn literal() { let _ = sqlx::query::<sqlx::Postgres>("SELECT 1"); }') || status=$?
if [ "$status" -ne 0 ]; then
  echo "FAIL clippy-sql: a query that is a string literal was refused, so the cases below prove nothing:"
  printf '%s\n' "$out" | sed 's/^/  /'
  exit 1
fi

refused "AssertSqlSafe around a built string" disallowed_methods sqlx::AssertSqlSafe \
  'pub fn built(name: &str) { let _ = sqlx::query::<sqlx::Postgres>(sqlx::AssertSqlSafe(format!("SELECT {name}"))); }'
refused "AssertSqlSafe brought in with use" disallowed_types sqlx::AssertSqlSafe \
  'use sqlx::AssertSqlSafe as Fine;
pub fn built(name: &str) { let _ = sqlx::query::<sqlx::Postgres>(Fine(format!("SELECT {name}"))); }'
refused "QueryBuilder" disallowed_types sqlx::QueryBuilder \
  'pub fn built(name: &str) { let _ = sqlx::QueryBuilder::<sqlx::Postgres>::new(format!("SELECT {name}")); }'
refused "raw_sql" disallowed_methods sqlx::raw_sql \
  'pub fn built(text: &'"'"'static str) { let _ = sqlx::raw_sql(text); }'

[ "$fail" -eq 0 ] && echo "ok clippy-sql: clippy refuses AssertSqlSafe, QueryBuilder and raw_sql"
exit "$fail"
