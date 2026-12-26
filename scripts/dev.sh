#!/usr/bin/env bash
# Runs the app for development: Rust server (rebuilds on change), queue worker, scheduler and Vite.
#
#   scripts/dev.sh                 mode from .env (FACEDIVE_MODE)
#   scripts/dev.sh platform        billing and limits on
#   scripts/dev.sh self-host       bring your own keys, no billing
#   PORT=8100 scripts/dev.sh       another port than 8000 for the app
set -euo pipefail

cd "$(dirname "$0")/.."

PG_BIN="${PG_BIN:-/usr/lib/postgresql/16/bin}"
PG_PORT="${FACEDIVE_PG_PORT:-5432}"

if [ -n "${1:-}" ]; then
    export FACEDIVE_MODE="$1"
fi

if [ -n "${PORT:-}" ]; then
    export SERVER_PORT="$PORT" APP_URL="http://localhost:$PORT"
fi

if [ ! -f .env ] || ! "$PG_BIN/pg_isready" -q -h 127.0.0.1 -p "$PG_PORT"; then
    echo "Local setup is missing or PostgreSQL is stopped; running scripts/dev-setup.sh"
    scripts/dev-setup.sh
fi

# package.json's `dev` already runs the server, the queue worker and Vite; the scheduler runs beside it.
npm exec -- nodemon --watch src --watch database/migrations --watch database/schema --watch Cargo.toml --watch Cargo.lock \
    --watch .env --ext rs,sql,toml,lock,env --delay 300ms --signal SIGTERM \
    --exec "cargo run --quiet -- schedule:work" &
scheduler=$!
trap 'kill "$scheduler" 2>/dev/null || true' EXIT

npm run dev
