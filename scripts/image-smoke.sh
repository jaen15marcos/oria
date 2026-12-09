#!/usr/bin/env bash
# Builds the image and drives it (spec 7.10), against the PostgreSQL of compose.yaml: the image
# migrates the development database, then serves. Needs a Docker daemon, curl, jq and a free port,
# so it is a CI step of its own and not part of scripts/check.sh.
# Usage: scripts/image-smoke.sh            IMAGE_PORT (default 8080) is the host port used.
set -euo pipefail
cd "$(dirname "$0")/.."

image=app:smoke
port=${IMAGE_PORT:-8080}
url="http://127.0.0.1:$port"
max_bytes=$((60 * 1024 * 1024))
tmp=$(mktemp -d "${TMPDIR:-/tmp}/image-smoke.XXXXXX")
container=""
cleanup() {
  [ -z "$container" ] || docker rm --force "$container" > /dev/null 2>&1 || true
  rm -r "$tmp"
}
trap cleanup EXIT

fail=0
bad() {
  echo "FAIL image-smoke: $*"
  fail=1
}

docker build --tag "$image" .

user=$(docker image inspect --format '{{.Config.User}}' "$image")
printf '%s\n' "$user" | grep -Eq '^[1-9][0-9]*(:[1-9][0-9]*)?$' || bad "the image's user is '$user', not a numeric user that is not root"

size=$(docker image inspect --format '{{.Size}}' "$image")
[ "$size" -le "$max_bytes" ] || bad "the image is $size bytes, over $max_bytes"

# The database: the one of compose.yaml, reached by its service name on the compose network.
scripts/dev-env.sh > /dev/null
docker compose up --detach --wait --quiet-pull
password=$(sed -n 's/^POSTGRES_PASSWORD=//p' .env)
network=$(docker inspect --format '{{range $name, $_ := .NetworkSettings.Networks}}{{$name}}{{end}}' "$(docker compose ps --quiet postgres)")
[ -n "$password" ] && [ -n "$network" ] || {
  echo "FAIL image-smoke: no POSTGRES_PASSWORD in .env, or the database container is on no network"
  exit 1
}
# Passed by name, so the value is on no command line.
export APP_DATABASE_URL="postgres://postgres:$password@postgres:5432/app"

# Migrations run once, before the server (spec 7.3). A second run finds nothing to do.
migrate() {
  docker run --rm --read-only --cap-drop ALL --security-opt no-new-privileges \
    --network "$network" --env APP_DATABASE_URL "$image" migrate 2>&1
}
migrate | grep -q 'migrations applied$' || bad "the image did not migrate the database"
[ "$(migrate)" = "app: 0 migrations applied" ] || bad "a second migrate did not say it applied nothing"

# Nothing in the image may need to write to its file system or hold a privilege.
container=$(docker run --detach --read-only --cap-drop ALL --security-opt no-new-privileges \
  --network "$network" --env APP_DATABASE_URL --publish "127.0.0.1:$port:8080" "$image")

up=0
for _ in $(seq 1 60); do
  if curl --silent --fail --max-time 2 --output /dev/null "$url/healthz"; then
    up=1
    break
  fi
  sleep 0.5
done
if [ "$up" -ne 1 ]; then
  echo "FAIL image-smoke: /healthz did not answer within 30 seconds. The container wrote:"
  docker logs "$container" 2>&1 | sed 's/^/  /'
  exit 1
fi

# status <path> prints the status code and leaves the body in $tmp/body and the headers in $tmp/headers.
status() {
  curl --silent --max-time 5 --output "$tmp/body" --dump-header "$tmp/headers" --write-out '%{http_code}' "$url$1"
}

[ "$(status /healthz)" = 200 ] && [ "$(jq -r .status "$tmp/body")" = ok ] || bad "/healthz did not answer 200 with status ok"
[ "$(status /readyz)" = 200 ] && [ "$(jq -r .status "$tmp/body")" = ready ] || bad "/readyz did not answer 200 with status ready"
[ "$(status /)" = 200 ] && grep -qi '<div id="root">' "$tmp/body" || bad "/ did not answer with the front end"
[ "$(status /onboarding/1)" = 200 ] && grep -qi '<div id="root">' "$tmp/body" || bad "a front-end path did not answer with the front end"

code=$(status /api/v1/nothing)
request_id=$(tr -d '\r' < "$tmp/headers" | sed -n 's/^x-request-id: //Ip')
if [ "$code" != 404 ] || [ -z "$request_id" ] ||
  [ "$(jq -r '.error.code' "$tmp/body")" != not_found ] ||
  [ "$(jq -r '.error.request_id' "$tmp/body")" != "$request_id" ]; then
  bad "an unknown /api path did not answer 404 in the error shape with its request ID"
fi

# The stop: SIGTERM must end the process itself. docker stop kills it after 30 seconds, which
# shows as a long wait and exit status 137.
started=$(date +%s)
docker stop --time 30 "$container" > /dev/null
took=$(($(date +%s) - started))
exit_code=$(docker inspect --format '{{.State.ExitCode}}' "$container")
[ "$exit_code" = 0 ] || bad "the container ended with status $exit_code after docker stop, expected 0"
[ "$took" -lt 10 ] || bad "docker stop took $took seconds"

# Every line the container wrote is one JSON object, and the stop is among them.
docker logs "$container" > "$tmp/log" 2>&1
[ -s "$tmp/log" ] || bad "the container logged nothing"
! grep -qF -- "$password" "$tmp/log" || bad "the log shows the database password"
jq --exit-status --slurp 'all(type == "object")' "$tmp/log" > /dev/null || bad "a log line is not a JSON object"
grep -q '"message":"stopped"' "$tmp/log" || bad "the log does not say the server stopped"

if [ "$fail" -ne 0 ]; then
  echo "The container wrote:"
  sed 's/^/  /' "$tmp/log"
  exit 1
fi
echo "ok image-smoke: built ($size bytes, user $user), migrated, ready with its database, served, stopped cleanly in ${took}s"
