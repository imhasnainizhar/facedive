#!/usr/bin/env bash
# Everything that must pass before a change is done: format, lint, types, build, tests. Stops at the first failure.
# Needs the local database from scripts/dev-setup.sh. Frontend tests are Vitest unit tests next to the code; Rust tests are in tests/.
set -euo pipefail

cd "$(dirname "$0")/.."

PG_BIN="${PG_BIN:-/usr/lib/postgresql/16/bin}"
PG_PORT="${FACEDIVE_PG_PORT:-5432}"
export FACEDIVE_TEST_DATABASE_URL="${FACEDIVE_TEST_DATABASE_URL:-postgres://facedive@127.0.0.1:$PG_PORT/facedive_test}"

passed=()
current=""

report() {
    status=$?
    if [ "$status" -ne 0 ]; then
        echo
        echo "FAILED at: $current (exit $status)"
        if [ "${#passed[@]}" -gt 0 ]; then
            echo "passed before it:"
            printf '  - %s\n' "${passed[@]}"
        fi
        echo "not run: everything after it"
    fi
}
trap report EXIT

step() {
    current="$1"
    shift
    echo
    echo "==> $current"
    "$@"
    passed+=("$current")
}

if ! "$PG_BIN/pg_isready" -q -h 127.0.0.1 -p "$PG_PORT"; then
    current="database"
    echo "PostgreSQL is not answering on 127.0.0.1:$PG_PORT. Run scripts/dev-setup.sh first." >&2
    exit 1
fi

if [ ! -d node_modules ]; then
    current="dependencies"
    echo "node_modules is missing. Run scripts/dev-setup.sh or npm ci first." >&2
    exit 1
fi

step "rust format" cargo fmt --check
step "rust lint (clippy)" cargo clippy --all-targets --all-features -- -D warnings
step "typescript types" npm run --silent types:check
step "frontend lint and format" npm run --silent check
step "frontend unit tests" npm run --silent test:unit
step "frontend build" npm run --silent build
step "rust tests" cargo test

echo
echo "ALL PASSED (${#passed[@]} steps):"
printf '  - %s\n' "${passed[@]}"
echo "Not covered: pages are not driven in a browser here."
