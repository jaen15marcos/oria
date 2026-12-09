#!/usr/bin/env bash
# The first step of scripts/check.sh: is there a PostgreSQL for the tests? The database tests
# fail without one; this says so at once and says what to do. It reads APP_TEST_DATABASE_URL
# from the environment (scripts/check.sh takes it from .env) and never prints it.
set -euo pipefail

how="write .env with scripts/dev-env.sh, then start the database with: docker compose up --detach --wait"
url=${APP_TEST_DATABASE_URL:-}
if [ -z "$url" ]; then
  echo "FAIL db-ready: APP_TEST_DATABASE_URL is not set: $how"
  exit 1
fi

# postgres://user:password@host:port/database, the form scripts/dev-env.sh writes.
pattern='^postgres(ql)?://[^@/]*@([A-Za-z0-9.-]+):([0-9]+)/[^/?]+(\?.*)?$'
if ! [[ $url =~ $pattern ]]; then
  echo "FAIL db-ready: APP_TEST_DATABASE_URL is not postgres://user:password@host:port/database"
  exit 1
fi
host=${BASH_REMATCH[2]}
port=${BASH_REMATCH[3]}

if ! (exec 3<> "/dev/tcp/$host/$port") 2> /dev/null; then
  echo "FAIL db-ready: nothing answers at the host and port of APP_TEST_DATABASE_URL: $how"
  exit 1
fi
echo "ok db-ready: a server answers at the host and port of APP_TEST_DATABASE_URL"
