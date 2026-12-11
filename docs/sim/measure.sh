#!/bin/bash
# For each key request of one signed-in person: how many SQL statements it runs, its payload in
# bytes (plain and as sent to a browser that accepts gzip), and its median time over 30 calls.
# Usage: measure.sh <base> <cookie> <postgres log file> <match id>
# Needs the server's database role to log every statement
# (ALTER ROLE <role> SET log_min_duration_statement = 0, then restart the server), and nothing
# else using that server while it runs. Sandbox only.
set -u
BASE=$1; COOKIE=$2; LOG=$3; MATCH=$4
printf '%-34s %8s %9s %9s %8s\n' request statements bytes gzipped median_ms
one() { # method path [body]
  local method=$1 path=$2 body=${3:-}
  local args=(-s -o /tmp/measure.body -X "$method" -H "Cookie: $COOKIE" -H "Origin: $BASE")
  [ -n "$body" ] && args+=(-H 'Content-Type: application/json' -d "$body")
  sleep 0.4
  local before; before=$(grep -c ' execute ' "$LOG")
  curl "${args[@]}" "$BASE$path"
  sleep 0.4
  local statements=$(( $(grep -c ' execute ' "$LOG") - before ))
  local bytes; bytes=$(wc -c < /tmp/measure.body)
  local zipped; zipped=$(curl "${args[@]}" -H 'Accept-Encoding: gzip, br' -w '%{size_download}' "$BASE$path")
  local times=()
  for _ in $(seq 30); do times+=("$(curl "${args[@]}" -w '%{time_total}' "$BASE$path")"); done
  local median; median=$(printf '%s\n' "${times[@]}" | sort -n | sed -n 15p | awk '{printf "%.1f", $1 * 1000}')
  printf '%-34s %8s %9s %9s %8s\n' "$method ${path:0:29}" "$statements" "$bytes" "$zipped" "$median"
}
one GET /api/v1/me
one GET /api/v1/profile
one POST /api/v1/matches/refresh '{}'
one GET /api/v1/matches
one GET /api/v1/today
one GET /api/v1/applications
one GET /api/v1/cv
one GET /api/v1/employer
one PUT "/api/v1/matches/$MATCH/mark" '{"mark":"saved"}'
one GET /
one GET "$(curl -s "$BASE/" | grep -o '/assets/index-[^"]*\.js' | head -1)"
