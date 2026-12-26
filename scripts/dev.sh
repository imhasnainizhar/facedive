#!/usr/bin/env bash
# Runs the app for development: Rust server (rebuilds on change), queue worker and Vite.
#
#   scripts/dev.sh                 mode from .env (FACEDIVE_MODE)
#   scripts/dev.sh platform        billing and limits on
#   scripts/dev.sh self-host       bring your own keys, no billing
set -euo pipefail

cd "$(dirname "$0")/.."

PG_BIN="${PG_BIN:-/usr/lib/postgresql/16/bin}"
PG_PORT="${FACEDIVE_PG_PORT:-5432}"

if [ -n "${1:-}" ]; then
    export FACEDIVE_MODE="$1"
fi

if [ ! -f .env ] || ! "$PG_BIN/pg_isready" -q -h 127.0.0.1 -p "$PG_PORT"; then
    echo "Local setup is missing or PostgreSQL is stopped; running scripts/dev-setup.sh"
    scripts/dev-setup.sh
fi

exec npm run dev
