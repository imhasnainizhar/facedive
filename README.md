# Facedive

A calendar and to-do app, with an AI agent to come. Built on [Laravel for Rust](https://laravel.com/rust) 0.5.0 (beta, pinned exactly), Inertia, React, TypeScript, Tailwind and PostgreSQL. Dark only.

NOTICE: Currently I m very busy with my other projects and do not have much CLAUDE CODE Agents free so I m stopping work on this project just for few days. Then I will continue again, this project is on my plan.

What works now (milestone 1):

- Accounts: sign-up, sign-in, password reset by email, name and time zone.
- Tasks with a date, time, length and tag; done and undone; delete with Undo.
- A week calendar and a list that show the same tasks, and events of your own.
- Six accent colours, and a landing page for people who are not signed in.
- Both modes below. In platform mode, Basic is limited to 50 new tasks a month.

Not built yet: the AI agent, memory, connections to Claude, ChatGPT, Google and Slack, and paying for Pro (`rules/later-milestones.md`).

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
PORT=8100 scripts/dev.sh      # same, on another port
```

Development uses two ports: 8000 for the app, which is the one to open, and 5173 for Vite, which serves the scripts and styles. Vite takes the next free port by itself; the app stops if its port is taken.

`dev-setup.sh` keeps the PostgreSQL data outside the repository (`~/.local/share/facedive/pg`, or `/var/lib/facedive/pg` when run as root) and writes `.env` from `.env.example`. Settings are in `.env.example`; `.env` is never committed.

A variable exported in your shell wins over `.env`. If `DATABASE_URL` is exported there, for another project for example, the scripts use that database instead: `unset DATABASE_URL` first.

Without Vite running, `npm run build` then `cargo run` serves the built assets.

### Queue worker and scheduler

Password-reset mail is queued, and the daily clean-up that removes tasks and events deleted more than 30 days ago is scheduled. Neither happens unless a queue worker and the scheduler are running:

```sh
laravel queue:work       # sends queued mail; `cargo run -- queue:work` without the laravel CLI
laravel schedule:work    # runs due scheduled tasks every minute, for development
```

`scripts/dev.sh` starts both. In production, keep `queue:work` running and call `schedule:run` from cron every minute (`* * * * * cd /path/to/facedive && ./facedive schedule:run >> /dev/null 2>&1`).

## Host it yourself

- **Use HTTPS on any computer that people share.** The browser keeps the pages you visited for its Back button. Facedive encrypts them and throws the key away when you sign out, but browsers only offer that encryption over HTTPS and on `localhost`. Over plain HTTP, the next person can press Back and see your calendar after you have signed out.
- **For a public installation, set `APP_ENV=production`, `APP_DEBUG=false` and `APP_URL` to the public address,** such as `APP_URL=https://calendar.example.com`. The links in password-reset mail start with `APP_URL`. `.env.example` is made for your own computer, so change these three lines. In production Facedive also answers only requests for the host in `APP_URL`.
- **Behind a reverse proxy, set `FACEDIVE_TRUSTED_PROXIES`** to its address or network, comma-separated for several: `FACEDIVE_TRUSTED_PROXIES=10.0.0.0/8`. Without it every visitor seems to come from the proxy: they share one sign-in limit, so a stranger's wrong passwords can lock you out. List only proxies you run, because their word on who is visiting is believed.
- **To offer a local model to everyone on your installation, set `FACEDIVE_LOCAL_AI_URL`** to the address of an OpenAI-compatible server, such as `FACEDIVE_LOCAL_AI_URL=http://localhost:11434/v1`. It must start with `http://` or `https://`, and the server refuses to start with it on the platform. People cannot type an address themselves.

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
| `src/config/facedive.rs` | the `FACEDIVE_*` settings and `Facedive::limits_on` |
| `src/http/handlers/` | one file per area: auth, pages, tasks, events, settings |
| `src/models/`, `database/migrations/` | models and the schema, with every constraint in the database |
| `resources/js/` | `types.ts`, `pages/`, `components/ui`, `components/shell`, `features/*` |

## License

Facedive is open source under the [MIT License](LICENSE).

Copyright (C) 2026 Hasnain Izhar
