# Facedive

A calendar and to-do app with an AI agent that works for you. Built on [Laravel for Rust](https://laravel.com/rust) 0.5.0 (beta, pinned exactly), Inertia, React, TypeScript, Tailwind and PostgreSQL. Dark only.

This is the milestone 1 skeleton: typed configuration, the database, every route of the interface contract (unbuilt ones answer 501) and a placeholder for every page. Only the landing and sign-in pages are real routes so far.

## Two modes

One installation runs in exactly one mode, set by `FACEDIVE_MODE`. Anything else stops the server from starting.

| | `platform` | `self-host` |
|---|---|---|
| Billing, plans, task limits | on | never shown or applied |
| AI | the platform's | you bring your own keys |
| Sign-up | open | the first person owns the installation; then closed unless `FACEDIVE_OPEN_SIGNUP=true` |

## Run it

Needs Rust 1.99 or later, Node 22 or later and PostgreSQL 16 binaries (`PG_BIN`, default `/usr/lib/postgresql/16/bin`).

```sh
scripts/dev-setup.sh          # local PostgreSQL, dev and test databases, migrations; safe to run twice
scripts/dev.sh                # server, queue worker and Vite; http://localhost:8000
scripts/dev.sh platform       # same, in platform mode
scripts/dev.sh self-host      # same, in self-host mode
```

`dev-setup.sh` keeps the PostgreSQL data outside the repository (`~/.local/share/facedive/pg`, or `/var/lib/facedive/pg` when run as root) and writes `.env` from `.env.example`. Settings are in `.env.example`; `.env` is never committed.

Without Vite running, `npm run build` then `cargo run` serves the built assets.

### Queue worker and scheduler

Password-reset mail is queued, and the daily clean-up that removes tasks and events deleted more than 30 days ago is scheduled. Neither happens unless a queue worker and the scheduler are running:

```sh
laravel queue:work       # sends queued mail; `cargo run -- queue:work` without the laravel CLI
laravel schedule:work    # runs due scheduled tasks every minute, for development
```

`scripts/dev.sh` starts both. In production, keep `queue:work` running and call `schedule:run` from cron every minute (`* * * * * cd /path/to/facedive && ./facedive schedule:run >> /dev/null 2>&1`).

## Check it

```sh
scripts/check.sh              # format, clippy, types, lint, build, all tests; stops at the first failure
cargo test mode               # one Rust test by name
```

Tests use the `facedive_test` database and give every test its own copy, so they run in parallel. `cargo test` alone needs the local PostgreSQL from `dev-setup.sh` to be running.

## Where things are

| | |
|---|---|
| `docs/` | the contract (`architecture/`), data model, design system and the user's rules (`ledger.md`) |
| `rules/` | what must be true for people |
| `src/config/facedive.rs` | `FACEDIVE_MODE`, `FACEDIVE_OPEN_SIGNUP` and `Facedive::limits_on` |
| `src/http/handlers/` | one file per area: auth, pages, tasks, events, settings |
| `src/models/`, `database/migrations/` | models and the schema, with every constraint in the database |
| `resources/js/` | `types.ts`, `pages/`, `components/ui`, `components/shell`, `features/*` |
