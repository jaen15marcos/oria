# Sourced by scripts/check.sh and the script tests that need the database. Exports
# APP_TEST_DATABASE_URL: the value in the environment or, when there is none, the one in the
# git-ignored .env that scripts/dev-env.sh writes. Only that line of the file is read.
if [ -z "${APP_TEST_DATABASE_URL:-}" ] && [ -f "$(dirname "${BASH_SOURCE[0]}")/../.env" ]; then
  APP_TEST_DATABASE_URL=$(sed -n 's/^APP_TEST_DATABASE_URL=//p' "$(dirname "${BASH_SOURCE[0]}")/../.env")
fi
export APP_TEST_DATABASE_URL
