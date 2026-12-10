#!/usr/bin/env bash
# Runs the server and the worker on this Mac with the product's model key (objective 13,
# LOG #74). The key lives in the macOS Keychain, never in a file: it is read here and handed
# only to the two processes, which keep it in memory as a secret and never log it.
#
# Once, store the key (the prompt does not echo it):
#   security add-generic-password -a "$USER" -s oria-app-anthropic -w
# Use a key from a separate Console workspace for the product, with a monthly spend limit;
# never the key the build agents use (Keychain item anthropic-oria).
#
# Optional, the job aggregator (LOG #78), once its terms are agreed:
#   security add-generic-password -a "$USER" -s oria-adzuna-id -w
#   security add-generic-password -a "$USER" -s oria-adzuna-key -w
#
# Usage: scripts/run-local.sh   (Ctrl-C stops both)
set -euo pipefail
cd "$(dirname "$0")/.."

if ! command -v security >/dev/null 2>&1; then
  echo "run-local: this script reads the macOS Keychain; elsewhere, set APP_ANTHROPIC_API_KEY from your secret store"
  exit 1
fi
if ! key=$(security find-generic-password -a "$USER" -s oria-app-anthropic -w 2>/dev/null); then
  echo "run-local: no Keychain item oria-app-anthropic; add it with:"
  echo "  security add-generic-password -a \"\$USER\" -s oria-app-anthropic -w"
  exit 1
fi
# The database URL comes from the git-ignored .env that scripts/dev-env.sh wrote (the
# Docker database; start it with: docker compose up --detach --wait).
database_url=$(sed -n 's/^DATABASE_URL=//p' .env 2>/dev/null || true)
[ -n "$database_url" ] || { echo "run-local: no DATABASE_URL in .env (run scripts/dev-env.sh)"; exit 1; }
[ -f web/dist/index.html ] || (cd web && npm run build)
cargo build --bin app

export APP_DATABASE_URL="$database_url"
target/debug/app migrate
adzuna_id=$(security find-generic-password -a "$USER" -s oria-adzuna-id -w 2>/dev/null || true)
adzuna_key=$(security find-generic-password -a "$USER" -s oria-adzuna-key -w 2>/dev/null || true)
# Only these processes see the keys; they are not exported to this shell.
if [ -n "$adzuna_id" ] && [ -n "$adzuna_key" ]; then
  APP_ANTHROPIC_API_KEY="$key" APP_ADZUNA_APP_ID="$adzuna_id" APP_ADZUNA_APP_KEY="$adzuna_key" target/debug/app worker &
else
  APP_ANTHROPIC_API_KEY="$key" target/debug/app worker &
fi
worker=$!
trap 'kill "$worker" 2>/dev/null' EXIT
APP_ANTHROPIC_API_KEY="$key" APP_BIND=127.0.0.1:8080 APP_STATIC_DIR=web/dist target/debug/app web
