#!/usr/bin/env bash
# Starts a local PostgreSQL, creates the dev and test databases and runs the migrations. Safe to run twice.
#
#   FACEDIVE_PG_PORT   port to listen on (default 5432)
#   FACEDIVE_PGDATA    where the cluster lives (default: outside the repo, see below)
#   PG_BIN             directory with initdb, pg_ctl and psql (default: PostgreSQL 16 under /usr/lib)
set -euo pipefail

cd "$(dirname "$0")/.."

PG_BIN="${PG_BIN:-/usr/lib/postgresql/16/bin}"
PG_PORT="${FACEDIVE_PG_PORT:-5432}"
PG_USER=facedive
DEV_DB=facedive_dev
TEST_DB=facedive_test

# PostgreSQL refuses to run as root, so as root the cluster belongs to the `postgres` system user.
if [ "$(id -u)" -eq 0 ]; then
    PGDATA="${FACEDIVE_PGDATA:-/var/lib/facedive/pg}"
    as_pg() { runuser -u postgres -- "$@"; }
    mkdir -p "$(dirname "$PGDATA")"
    chown postgres:postgres "$(dirname "$PGDATA")"
else
    PGDATA="${FACEDIVE_PGDATA:-${XDG_DATA_HOME:-$HOME/.local/share}/facedive/pg}"
    as_pg() { "$@"; }
    mkdir -p "$(dirname "$PGDATA")"
fi
LOG="$(dirname "$PGDATA")/postgres.log"

psql_admin() { as_pg "$PG_BIN/psql" -h 127.0.0.1 -p "$PG_PORT" -U "$PG_USER" -d postgres -v ON_ERROR_STOP=1 -qtA "$@"; }

if [ ! -f "$PGDATA/PG_VERSION" ]; then
    echo "creating the cluster in $PGDATA"
    # Trust authentication is fine here: the server listens on 127.0.0.1 only and holds development data.
    as_pg "$PG_BIN/initdb" -D "$PGDATA" -U "$PG_USER" -A trust -E UTF8 --locale=C.UTF-8 >/dev/null
fi

if ! as_pg "$PG_BIN/pg_ctl" -D "$PGDATA" status >/dev/null 2>&1; then
    echo "starting PostgreSQL on 127.0.0.1:$PG_PORT"
    as_pg "$PG_BIN/pg_ctl" -D "$PGDATA" -l "$LOG" -w \
        -o "-p $PG_PORT -c listen_addresses=127.0.0.1 -c unix_socket_directories=/tmp" start >/dev/null
fi

for db in "$DEV_DB" "$TEST_DB"; do
    if [ -z "$(psql_admin -c "SELECT 1 FROM pg_database WHERE datname = '$db'")" ]; then
        echo "creating database $db"
        psql_admin -c "CREATE DATABASE $db"
    fi
done

if [ ! -d node_modules ]; then
    echo "installing npm packages"
    npm ci --no-audit --no-fund
fi

if [ ! -f .env ]; then
    echo "creating .env from .env.example"
    cp .env.example .env
fi
sed -i "s#^DATABASE_URL=.*#DATABASE_URL=postgres://$PG_USER@127.0.0.1:$PG_PORT/$DEV_DB#" .env

if ! grep -q '^APP_KEY=.\+' .env; then
    cargo run --quiet -- key:generate
fi

echo "migrating $DEV_DB"
cargo run --quiet -- migrate

echo "migrating $TEST_DB"
DATABASE_URL="postgres://$PG_USER@127.0.0.1:$PG_PORT/$TEST_DB" cargo run --quiet -- migrate

echo "ready: postgres://$PG_USER@127.0.0.1:$PG_PORT/$DEV_DB"
