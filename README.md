# Facedive

Facedive is a web app for planning your time: a to-do list and a week calendar that show the same work. It is for people who want their tasks and appointments in one place, with an AI agent that can move them around and undo what it did. You can host it yourself with your own AI keys, or run it as a platform with paid plans. It is built on [Laravel for Rust](https://laravel.com/rust) 0.5.0 (beta, pinned exactly), Inertia, React, TypeScript, Tailwind, three.js and PostgreSQL. It is dark only.

## What it does

**Calendar and tasks**

- Tasks with a date, start time, length and tag; done and undone; delete with Undo.
- Events of your own, on a week calendar (one day at a time on a phone) and in a list.
- With a mouse or pen: drag a task or event to another time or day, drag its lower edge to change its length, or drag across empty time to select a range for a new task or event.

**AI agent and memory**

- A chat beside the calendar that adds, moves and edits your tasks and events. Each change has Undo, and it asks before deleting. It cannot plan agent runs.
- Its window can be moved, resized, docked as a side panel and shrunk to a small pill. On a phone it fills the screen.
- It can remember your preferences and habits, and draft the rest of your week for you to accept or dismiss. You can read, edit and delete every memory, and turn learning off.

**Agent runs**

- Put work for an outside agent on the calendar, once or repeating. It runs through an Anthropic or OpenAI API key, a routine you made in your Claude app, or your own Claude or ChatGPT app through the connector.
- A run through an API key or a routine cannot see your tasks and events.

**Connections**

- The Claude and ChatGPT apps, and other apps that speak MCP, can read and plan your calendar once you allow them.
- Two-way sync with your main Google Calendar, Google Drive files on tasks, and Slack (add tasks, get your plan for the day).

**Accounts**

- Sign-up, sign-in, password reset by email, name and time zone.
- A near-white accent by default. A signed-in person can pick blue, red, orange, green, purple or pink in Settings > Appearance.
- A landing page for people who are not signed in, with 3D scenes. Phones, browsers without WebGL 2 and people who asked for less motion get still pictures in their place.

Planned, not built yet: several calendars for each person, shared with people you invite ([`rules/sharing.md`](rules/sharing.md)).

## Switching on the integrations

Everything below is optional. Set the variables in `.env` and restart; `.env.example` lists them all but `RESEND_API_KEY` and `MAIL_FROM_ADDRESS`. A group is set whole or left empty; half a group stops the server from starting. In these addresses `APP_URL` is your own public address.

| For | Needs |
|---|---|
| AI, self-host | Each person saves their own Anthropic, OpenAI or Google key in Settings > AI models. Or set `FACEDIVE_LOCAL_AI_URL` to an OpenAI-compatible server for everyone |
| AI, platform | `FACEDIVE_ANTHROPIC_KEY`, `FACEDIVE_OPENAI_KEY`, `FACEDIVE_GOOGLE_KEY`; a provider without a key is not offered |
| Agent runs | The Anthropic or OpenAI key above, a Claude routine saved in Settings > Agent runs, or a connected Claude or ChatGPT app |
| Claude and ChatGPT apps | No variables. Settings > Connected apps shows the address (`APP_URL/mcp`) and the steps. The app has to be able to reach your server |
| Google Calendar | `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` from your own Google Cloud OAuth client, with the Calendar API switched on and `APP_URL/google/callback` as a redirect address |
| Google Drive | The Google Calendar pair, plus `GOOGLE_PICKER_KEY` and `GOOGLE_PROJECT_NUMBER`, with the Picker API switched on and `APP_URL` as an authorised JavaScript origin |
| Slack | `SLACK_CLIENT_ID`, `SLACK_CLIENT_SECRET`, `SLACK_SIGNING_SECRET` from your own Slack app, made with [`docs/setup/slack-app.yaml`](docs/setup/slack-app.yaml). Slack needs a public https address |
| Payments, platform only | `STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET`, `STRIPE_PRO_PRICE` (a monthly 30 US dollar price). Send the webhook to `APP_URL/stripe/webhook` with the events listed in `src/billing/sync.rs` |
| Real email | `MAIL_MAILER=resend` with `RESEND_API_KEY` and `MAIL_FROM_ADDRESS`. The default, `log`, only writes mail to the log |

**Not yet tried against the real services:** Stripe, Google, Slack and agent runs (Claude, OpenAI, routines) were written from the providers' published descriptions and have not been run against real accounts. Connecting from ChatGPT still has to be proven with a real account.

## Two modes

One installation runs in exactly one mode, set by `FACEDIVE_MODE`. Anything else stops the server from starting.

| | `platform` | `self-host` |
|---|---|---|
| Plans and limits | Basic is free: calendar and 50 new tasks a month. Pro, 30 US dollars a month, adds unlimited tasks, AI, agent runs, memory, connected apps, Google and Slack | never shown or applied |
| AI | Facedive's keys; Pro includes 15 US dollars of usage a month at cost, then it pauses until credits are bought | your own keys or your own model server |
| Sign-up | open | the first person owns the installation; then closed unless `FACEDIVE_OPEN_SIGNUP=true` |

## Run it

Needs Rust 1.99 or later, Node 22.18+, 24.11+ or 26+ (not 23 or 25) and PostgreSQL. The scripts look for PostgreSQL 16 in `/usr/lib/postgresql/16/bin`.

```sh
scripts/dev-setup.sh          # local PostgreSQL, dev and test databases, migrations; safe to run twice
scripts/dev.sh                # server, queue worker, scheduler and Vite; http://localhost:8000
scripts/dev.sh platform       # same, in platform mode
scripts/dev.sh self-host      # same, in self-host mode
PORT=8100 scripts/dev.sh      # same, on another port
```

Open port 8000. Vite uses 5173 for scripts and styles and takes the next free port by itself; the server does not start if its own port is taken. Without Vite, `npm run build` then `cargo run` serves the built assets.

`dev-setup.sh` keeps the PostgreSQL data outside the repository (`~/.local/share/facedive/pg`, or `/var/lib/facedive/pg` as root; `FACEDIVE_PGDATA` overrides it), writes `.env` from `.env.example` if there is none, and points `DATABASE_URL` in it at the local database. `.env` is never committed. A variable exported in your shell wins over `.env`, so if `DATABASE_URL` is exported for another project, `unset DATABASE_URL` first.

### Another PostgreSQL location or port

`PG_BIN` is the directory holding `initdb`, `pg_ctl`, `psql` and `pg_isready`; `FACEDIVE_PG_PORT` is the port (default 5432). Give both to every script, or export them. Setup, tests and the app have been seen working on PostgreSQL 18.7 with:

```sh
export PG_BIN=/usr/bin FACEDIVE_PG_PORT=5442
scripts/dev-setup.sh
scripts/dev.sh
```

## Host it

```sh
cp .env.example .env          # then edit it: see the list below
npm ci
npm run build
cargo build --release
./target/release/facedive key:generate
./target/release/facedive migrate --force
./target/release/facedive serve
```

Set `FACEDIVE_MODE`, `DATABASE_URL`, `APP_ENV`, `APP_DEBUG` and `APP_URL` before you start. Start the binary from the project directory, which holds `public/`, `resources/` and `storage/`, or set `APP_BASE_PATH` to it. The server listens on `127.0.0.1:8000`; `SERVER_HOST` and `SERVER_PORT` change that. `GET /up` is the health check. Keep `APP_KEY`: saved AI keys and connections are encrypted with it.

Beside the server, keep a queue worker running (it sends password-reset mail) and call the scheduler from cron every minute (daily clean-up, such as removing tasks and events deleted more than 30 days ago):

```sh
./target/release/facedive queue:work
```

```cron
* * * * * cd /path/to/facedive && ./target/release/facedive schedule:run >> /dev/null 2>&1
```

Agent runs, Google sync, the daily Slack plan, learning and billing checks happen inside the server process.

- **Use HTTPS on any computer that people share.** The browser keeps the pages you visited for its Back button. Facedive encrypts them and throws the key away when you sign out, but browsers only offer that encryption over HTTPS and on `localhost`. Over plain HTTP, the next person can press Back and see your calendar after you have signed out.
- **For a public installation, set `APP_ENV=production`, `APP_DEBUG=false` and `APP_URL` to the public address,** such as `APP_URL=https://calendar.example.com`. The links in password-reset mail start with `APP_URL`. `.env.example` is made for your own computer, so change these three lines. In production Facedive also answers only requests for the host in `APP_URL` and its subdomains.
- **Behind a reverse proxy, set `FACEDIVE_TRUSTED_PROXIES`** to its address or network, comma-separated for several: `FACEDIVE_TRUSTED_PROXIES=10.0.0.0/8`. Without it every visitor seems to come from the proxy: they share one sign-in limit, so a stranger's wrong passwords can lock you out. List only proxies you run, because their word on who is visiting is believed.
- **To offer a local model to everyone on a self-host installation, set `FACEDIVE_LOCAL_AI_URL`** to the address of an OpenAI-compatible server, such as `FACEDIVE_LOCAL_AI_URL=http://localhost:11434/v1`. It must start with `http://` or `https://`, and the server refuses to start with it on the platform. People cannot type an address themselves.

## Check it

```sh
scripts/check.sh              # format, clippy, types, lint, unit tests, build, Rust tests; stops at the first failure
npm run test:unit             # frontend tests
cargo test --test mode        # one Rust test file, tests/mode.rs
```

`check.sh` needs the database from `dev-setup.sh` running and `node_modules` installed. It does not drive the pages in a browser. Rust tests use the `facedive_test` database and give every test its own copy, so they run in parallel. `check.sh` follows `FACEDIVE_PG_PORT`; `cargo test` on its own expects port 5432, so on another port run it with `FACEDIVE_TEST_DATABASE_URL=postgres://facedive@127.0.0.1:5442/facedive_test`.

## Where things are

| | |
|---|---|
| `rules/` | what must be true for people |
| `docs/` | contracts (`architecture/`), design system, setup files and the owner's decisions (`ledger.md`); `docs/index.md` is the map |
| `src/routes/` | every address |
| `src/config/` | the `FACEDIVE_*`, Stripe, Google and Slack settings |
| `src/http/handlers/` | one file per area |
| `src/planner/` | the only code that creates, edits, deletes and restores tasks and events |
| `src/{agent,runs,connect,memory,billing,google,slack}/` | the agent, runs, connector, memory, payments and connections |
| `src/models/`, `database/migrations/` | models and the schema |
| `resources/js/` | `types.ts`, `pages/`, `components/`, `features/*` |
| `tests/`, `scripts/` | Rust tests; set-up, development and check scripts |

## License

Facedive is open source under the [MIT License](LICENSE).

Copyright (C) 2026 Hasnain Izhar
