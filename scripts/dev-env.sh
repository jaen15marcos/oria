#!/usr/bin/env bash
# Writes .env (git-ignored) for the local PostgreSQL of compose.yaml: a random password and
# the two database URLs. An .env that exists is left as it is. Docker compose, scripts/check.sh
# and the database tests read the file; nothing in it is ever committed.
# Usage: scripts/dev-env.sh [directory to write .env in, default the repository]
set -euo pipefail
cd "${1:-"$(dirname "$0")/.."}"

if [ -e .env ]; then
  echo "dev-env: .env exists, left as it is"
  exit 0
fi

# 32 hexadecimal characters: no character needs quoting in a URL, a shell or the compose file.
password=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')
if ! printf '%s' "$password" | grep -Eq '^[0-9a-f]{32}$'; then
  echo "FAIL dev-env: could not make a random password"
  exit 1
fi

umask 077
{
  printf 'POSTGRES_PASSWORD=%s\n' "$password"
  printf 'DATABASE_URL=postgres://postgres:%s@127.0.0.1:5432/app\n' "$password"
  printf 'APP_TEST_DATABASE_URL=postgres://postgres:%s@127.0.0.1:5432/postgres\n' "$password"
} > .env
echo "dev-env: wrote .env; start the database with: docker compose up --detach --wait"
