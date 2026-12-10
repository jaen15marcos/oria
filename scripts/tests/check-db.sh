#!/usr/bin/env bash
# Acceptance test for M0-07: scripts/check.sh asks for the test database before anything else
# and never passes without one, and scripts/dev-env.sh writes the .env that names it.
set -euo pipefail
cd "$(dirname "$0")/../.."

tmp=$(mktemp -d "${TMPDIR:-/tmp}/check-db.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
fail=0
secret=seeded-pass-7f3a

# refuses <label> <text the message must contain> [url]
refuses() {
  local label=$1 text=$2 out status=0
  if [ "$#" -eq 3 ]; then
    out=$(APP_TEST_DATABASE_URL=$3 scripts/db-ready.sh 2>&1) || status=$?
  else
    out=$(env -u APP_TEST_DATABASE_URL scripts/db-ready.sh 2>&1) || status=$?
  fi
  if [ "$status" -ne 1 ]; then
    echo "FAIL check-db: $label: expected exit status 1, got $status"
    fail=1
  elif ! printf '%s\n' "$out" | grep -qF -- "$text" || ! printf '%s\n' "$out" | grep -qF APP_TEST_DATABASE_URL; then
    echo "FAIL check-db: $label: the message lacks '$text' or the name of the variable"
    fail=1
  elif printf '%s\n' "$out" | grep -qF -- "$secret"; then
    echo "FAIL check-db: $label: the message shows the URL"
    fail=1
  fi
}

refuses "no variable" "is not set"
refuses "an empty variable" "is not set" ""
refuses "not a URL" "is not postgres://" "$secret"
refuses "no port" "is not postgres://" "postgres://app:$secret@127.0.0.1/app"
refuses "no database" "is not postgres://" "postgres://app:$secret@127.0.0.1:5432"
refuses "another scheme" "is not postgres://" "http://app:$secret@127.0.0.1:5432/app"
refuses "a host that is a command" "is not postgres://" "postgres://app:$secret@\$(id):5432/app"
# Port 1: nobody listens there.
refuses "nobody listens" "nothing answers" "postgres://app:$secret@127.0.0.1:1/app"

# The real one, as scripts/check.sh has it. Its absence fails this test: it is never skipped.
if ! out=$(. scripts/test-db-env.sh && scripts/db-ready.sh 2>&1); then
  echo "FAIL check-db: scripts/db-ready.sh does not find the test database of this run: $out"
  fail=1
fi

# scripts/check.sh takes the URL from .env and asks for the database, before any other step.
first=$(grep -n '^step ' scripts/check.sh | head -n 1)
first_line=${first%%:*}
ready=$(grep -n '^scripts/db-ready\.sh$' scripts/check.sh | head -n 1 | cut -d: -f1)
env_line=$(grep -n '^\. scripts/test-db-env\.sh$' scripts/check.sh | head -n 1 | cut -d: -f1)
if [ -z "$ready" ] || [ -z "$env_line" ] || [ "$ready" -ne $((first_line + 1)) ] || [ "$env_line" -ge "$first_line" ]; then
  echo "FAIL check-db: scripts/check.sh does not source scripts/test-db-env.sh and then run scripts/db-ready.sh as its first step"
  fail=1
fi

# Tools off the path: scripts/check.sh sources .tools/env.sh only where the machine has one,
# before the first step. CI has none and must not need it.
tools=$(grep -n -A2 '^if \[ -f \.tools/env\.sh \]; then$' scripts/check.sh | tr '\n' ' ')
tools_line=${tools%%:*}
case "$tools" in
  *'-  . .tools/env.sh '*'-fi '*) ;;
  *) tools_line="" ;;
esac
if [ -z "$tools_line" ] || [ "$tools_line" -ge "$first_line" ] || [ "$(grep -c '\.tools' scripts/check.sh)" -ne 3 ]; then
  echo "FAIL check-db: scripts/check.sh does not source .tools/env.sh, and only if it exists, before its first step"
  fail=1
fi

# scripts/test-db-env.sh: the environment first, then the one line of .env, and nothing else of it.
mkdir "$tmp/repo" "$tmp/repo/scripts"
cp scripts/test-db-env.sh "$tmp/repo/scripts/"
from() { (cd "$tmp" && . repo/scripts/test-db-env.sh && printf '%s' "${APP_TEST_DATABASE_URL-unset}/${OTHER-unset}"); }
[ "$(env -u APP_TEST_DATABASE_URL -u OTHER bash -c "$(declare -f from); tmp=$tmp; from")" = "unset/unset" ] || {
  echo "FAIL check-db: scripts/test-db-env.sh made up a URL with no .env"
  fail=1
}
printf 'OTHER=x\nAPP_TEST_DATABASE_URL=from-file\n' > "$tmp/repo/.env"
[ "$(env -u APP_TEST_DATABASE_URL -u OTHER bash -c "$(declare -f from); tmp=$tmp; from")" = "from-file/unset" ] || {
  echo "FAIL check-db: scripts/test-db-env.sh did not take the URL, and only the URL, from .env"
  fail=1
}
[ "$(env -u OTHER APP_TEST_DATABASE_URL=from-env bash -c "$(declare -f from); tmp=$tmp; from")" = "from-env/unset" ] || {
  echo "FAIL check-db: scripts/test-db-env.sh let .env win over the environment"
  fail=1
}

# scripts/dev-env.sh: three values, one random password, nobody else may read the file.
mkdir "$tmp/one" "$tmp/two"
scripts/dev-env.sh "$tmp/one" > /dev/null
scripts/dev-env.sh "$tmp/two" > /dev/null
password=$(sed -n 's/^POSTGRES_PASSWORD=//p' "$tmp/one/.env")
want="POSTGRES_PASSWORD=$password
DATABASE_URL=postgres://postgres:$password@127.0.0.1:5432/app
APP_TEST_DATABASE_URL=postgres://postgres:$password@127.0.0.1:5432/postgres"
if ! printf '%s' "$password" | grep -Eq '^[0-9a-f]{32}$' || [ "$(cat "$tmp/one/.env")" != "$want" ]; then
  echo "FAIL check-db: scripts/dev-env.sh did not write the three values with one 32-character password"
  fail=1
fi
if cmp -s "$tmp/one/.env" "$tmp/two/.env"; then
  echo "FAIL check-db: scripts/dev-env.sh wrote the same password twice"
  fail=1
fi
if [ "$(ls -l "$tmp/one/.env" | cut -c1-10)" != "-rw-------" ]; then
  echo "FAIL check-db: the .env of scripts/dev-env.sh can be read by others"
  fail=1
fi
cp "$tmp/one/.env" "$tmp/before"
out=$(scripts/dev-env.sh "$tmp/one")
if ! cmp -s "$tmp/one/.env" "$tmp/before" || ! printf '%s' "$out" | grep -qF "left as it is"; then
  echo "FAIL check-db: scripts/dev-env.sh changed an .env that was there"
  fail=1
fi
# The URL it writes is one scripts/db-ready.sh can read: past the form, on to the port.
written=$(sed -n 's/^APP_TEST_DATABASE_URL=//p' "$tmp/one/.env" | sed 's/:5432\//:1\//')
out=$(APP_TEST_DATABASE_URL=$written scripts/db-ready.sh 2>&1) || true
if ! printf '%s' "$out" | grep -qF "nothing answers"; then
  echo "FAIL check-db: the URL scripts/dev-env.sh writes is not in the form scripts/db-ready.sh reads"
  fail=1
fi

# The file is never committed, and the compose file takes the password from it.
git check-ignore --quiet .env || {
  echo "FAIL check-db: .env is not git-ignored"
  fail=1
}
grep -Eq '^    image: postgres:18@sha256:[0-9a-f]{64}$' compose.yaml || {
  echo "FAIL check-db: compose.yaml does not pin PostgreSQL 18 by digest"
  fail=1
}
grep -qF -- '- "127.0.0.1:5432:5432"' compose.yaml || {
  echo "FAIL check-db: compose.yaml does not publish port 5432 on localhost only"
  fail=1
}
grep -qF 'POSTGRES_PASSWORD: ${POSTGRES_PASSWORD:?' compose.yaml || {
  echo "FAIL check-db: compose.yaml does not take the password from .env"
  fail=1
}

[ "$fail" -eq 0 ] && echo "ok check-db: no database, no check; dev-env.sh writes a private .env"
exit "$fail"
