#!/usr/bin/env bash
# Acceptance test for M0-05: the binary refuses to start without a mode or without its
# configuration, and says why. Every case ends before a port is opened.
set -euo pipefail
cd "$(dirname "$0")/../.."

tmp=$(mktemp -d "${TMPDIR:-/tmp}/app.XXXXXX")
trap 'rm -r "$tmp"' EXIT
fail=0

cargo build --locked --quiet --bin app
app=$(cargo metadata --no-deps --format-version 1 | jq -r '.target_directory')/debug/app

mkdir "$tmp/empty" "$tmp/dist"
: > "$tmp/dist/index.html"

# refuses <label> <text the message must contain> [NAME=value]... [-- argument...]
# Runs the binary with only the given APP_ variables set.
refuses() {
  local label=$1 text=$2 out status=0
  shift 2
  local vars=()
  while [ "$#" -gt 0 ] && [ "$1" != "--" ]; do
    vars+=("$1")
    shift
  done
  [ "$#" -eq 0 ] || shift
  out=$(env -u APP_BIND -u APP_STATIC_DIR "${vars[@]}" "$app" "$@" 2>&1) || status=$?
  if [ "$status" -ne 1 ]; then
    echo "FAIL $label: expected exit status 1, got $status"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  elif ! printf '%s\n' "$out" | grep -qF -- "$text"; then
    echo "FAIL $label: message lacks '$text'"
    printf '%s\n' "$out" | sed 's/^/  /'
    fail=1
  fi
}

refuses "no mode" "usage: app <web|worker>" X=1
refuses "an unknown mode" "unknown mode 'serve'" X=1 -- serve
refuses "the worker mode" "worker mode is not built yet" X=1 -- worker
refuses "web without configuration" "missing field \`bind\`" X=1 -- web
# The next message names static_dir and not bind: APP_BIND was read from the environment.
refuses "web with only APP_BIND" "missing field \`static_dir\`" APP_BIND=127.0.0.1:8080 -- web
refuses "web with only APP_STATIC_DIR" "missing field \`bind\`" "APP_STATIC_DIR=$tmp/dist" -- web
refuses "web with a wrong address" 'invalid socket address syntax for key "BIND"' APP_BIND=nowhere "APP_STATIC_DIR=$tmp/dist" -- web
refuses "web with no built front end" "index.html" APP_BIND=127.0.0.1:8080 "APP_STATIC_DIR=$tmp/empty" -- web

[ "$fail" -eq 0 ] && echo "ok app: the binary refuses to start without a mode or its configuration"
exit "$fail"
