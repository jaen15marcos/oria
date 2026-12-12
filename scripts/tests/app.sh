#!/usr/bin/env bash
# Acceptance test for M0-05 and M0-07: the binary refuses to start without a mode or without
# its configuration and says why, and `migrate` applies the migrations once. Every case ends
# before a port is opened. Needs APP_TEST_DATABASE_URL (scripts/check.sh takes it from .env).
set -euo pipefail
cd "$(dirname "$0")/../.."

tmp=$(mktemp -d "${TMPDIR:-/tmp}/app.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0

. scripts/test-db-env.sh
if [ -z "${APP_TEST_DATABASE_URL:-}" ]; then
  echo "FAIL app: APP_TEST_DATABASE_URL is not set: write .env with scripts/dev-env.sh and start the database"
  exit 1
fi
# What must never be printed: the password of the real URL, and the one seeded in the cases.
password=${APP_TEST_DATABASE_URL#*://*:}
password=${password%%@*}
seeded=seeded-pass-7f3a
url="postgres://app:$seeded@127.0.0.1:1/app"

cargo build --locked --quiet --bin app
app=$(cargo metadata --no-deps --format-version 1 | jq -r '.target_directory')/debug/app

mkdir "$tmp/empty" "$tmp/dist"
: > "$tmp/dist/index.html"

# run_app <label> <expected exit status> <text the output must contain> [NAME=value]... [-- argument...]
# Runs the binary with only the given APP_ variables set.
run_app() {
  local label=$1 want=$2 text=$3 out status=0
  shift 3
  local vars=()
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    vars+=("$1")
    shift
  done
  [ "$#" -eq 0 ] || shift
  out=$(env -u APP_BIND -u APP_STATIC_DIR -u APP_DATABASE_URL -u APP_FLAGS_REFRESH_SECONDS "${vars[@]}" "$app" "$@" 2>&1) || status=$?
  if printf '%s\n' "$out" | grep -qF -e "$password" -e "$seeded"; then
    echo "FAIL $label: the output shows the password of a database URL"
    fail=1
    return
  fi
  if [ "$status" -ne "$want" ]; then
    echo "FAIL $label: expected exit status $want, got $status"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  elif ! printf '%s\n' "$out" | grep -qF -- "$text"; then
    echo "FAIL $label: message lacks '$text'"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}
refuses() {
  local label=$1 text=$2
  shift 2
  run_app "$label" 1 "$text" "$@"
}

refuses "no mode" "usage: app <web|worker|migrate|companies|reports|numbers>" X=1
refuses "an unknown mode" "unknown mode 'serve'" X=1 -- serve
refuses "the worker without a database" "missing field \`database_url\`" X=1 -- worker
refuses "web without configuration" "missing field \`bind\`" X=1 -- web
# The next message names static_dir and not bind: APP_BIND was read from the environment.
refuses "web with only APP_BIND" "missing field \`static_dir\`" APP_BIND=127.0.0.1:8080 -- web
refuses "web with only APP_STATIC_DIR" "missing field \`bind\`" "APP_STATIC_DIR=$tmp/dist" -- web
refuses "web with a wrong address" 'invalid socket address syntax for key "BIND"' APP_BIND=nowhere "APP_STATIC_DIR=$tmp/dist" "APP_DATABASE_URL=$url" -- web
refuses "web with no built front end" "index.html" APP_BIND=127.0.0.1:8080 "APP_STATIC_DIR=$tmp/empty" "APP_DATABASE_URL=$url" -- web
refuses "web without APP_DATABASE_URL" "missing field \`database_url\`" APP_BIND=127.0.0.1:8080 "APP_STATIC_DIR=$tmp/dist" -- web
refuses "web with a database URL that is none" "not a PostgreSQL URL" APP_BIND=127.0.0.1:8080 "APP_STATIC_DIR=$tmp/dist" "APP_DATABASE_URL=$seeded" -- web
refuses "web with a refresh time of zero" "FLAGS_REFRESH_SECONDS" APP_BIND=127.0.0.1:8080 "APP_STATIC_DIR=$tmp/dist" "APP_DATABASE_URL=$url" APP_FLAGS_REFRESH_SECONDS=0 -- web
refuses "migrate without APP_DATABASE_URL" "missing field \`database_url\`" X=1 -- migrate
refuses "migrate with a database URL that is none" "not a PostgreSQL URL" "APP_DATABASE_URL=$seeded" -- migrate

# The test database: the first run applies what is missing (nothing, if an earlier run of this
# test did), the second finds nothing to do.
run_app "migrate" 0 "migrations applied" "APP_DATABASE_URL=$APP_TEST_DATABASE_URL" -- migrate
run_app "migrate a second time" 0 "app: 0 migrations applied" "APP_DATABASE_URL=$APP_TEST_DATABASE_URL" -- migrate

[ "$fail" -eq 0 ] && echo "ok app: the binary refuses to start without a mode or its configuration, and migrates once"
exit "$fail"
