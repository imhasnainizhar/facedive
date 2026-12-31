Rev: 10 | Updated: 2026-12-28

# Agent runs: contract, data and design

Serves rules/agent-runs.md. What the providers allow, and why our own scheduler starts everything, is in agent-runs.md. General conventions are in interface-contract.md. Both modes have runs. On the platform, running again, planning, changing, restoring or starting a run and saving a routine need Pro: a Basic person gets 403 `pro_only` (billing.md, "Where the plan is asked").

## Shape
```
tick, every 5 s in the server process
  claim: plans whose next_at has passed ──► one row in runs per slot, next_at moves on
  step:  every live run whose check_at has passed is leased and moved ONE step in a background task
           starting ─► session made ─► work sent ─► running ─► done | failed | stopped
browser ── GET /runs?from&to ──► stored runs + coming slots worked out from the plans
```
| Module | Owns |
|---|---|
| `src/runs/clock.rs` | slots: which days a plan falls on, and their moments. Pure, no database |
| `src/runs/plans/` | create, edit, cancel, restore a plan or one day; Run now; Again; new moments when a person changes time zone |
| `src/runs/driver/` | claim and step: the only code that talks to a provider about a run: starts, follows and stops it |
| `src/runs/power.rs` | the `Power` trait, its answers, and choosing the power of a run |
| `src/runs/powers/{claude,openai,routine}.rs` | one provider each; `http.rs` the shared call, `work.rs` the words sent and the answer |
| `src/runs/routines.rs` | save and remove a person's routines |
| `src/runs/reason.rs` | why a run failed: codes and the sentences people read |
| `src/http/handlers/{runs,run_settings}.rs` | HTTP only |
| `resources/js/features/runs/` | the form, the open run, the polling |
| `resources/js/features/settings/RunsPane.tsx` | Settings > Agent runs |

## Configuration
`FACEDIVE_RUNS_STAND_IN_URL`: read only when `APP_ENV=local`; sends all three powers to a stand-in server for checks in a browser. The server refuses to start when it is set in any other environment, because it would send real keys elsewhere.

## Data
| Table | Fields | Constraints | Serves |
|---|---|---|---|
| run_plans | id, user_id, idempotency_key uuid, title, instructions, power, model, routine_id, spend_limit_cents int, first_on date, start_minute smallint, repeats, next_on date, next_at timestamptz, deleted_at, timestamps | unique (user_id, idempotency_key); title 1 to 200; instructions 1 to 10000; power in claude, openai, claude_app; repeats in never, daily, weekdays, weekly; start_minute 0 to 1439; model and spend_limit_cents (10 to 5000) set exactly when power is not claude_app; routine_id only with claude_app, set null when the routine goes; next_on and next_at both set or both null; user_id cascades | RUN-01, 09, 10, 14 |
| runs | id, user_id, plan_id, slot_on date, idempotency_key uuid, starts_at, title, instructions, power, model, routine_id, spend_limit_cents, state, session_id, url, sent_at, stop_requested_at timestamptz, result, reason, cost_cents, started_at, finished_at, check_at, lease_until, tries smallint, interrupts smallint, timestamps | **unique (plan_id, slot_on)**; unique (user_id, idempotency_key); at least one of slot_on and idempotency_key is set; state in starting, running, waiting, handed_over, done, failed, stopped, cancelled; reason set exactly when failed, or stopped by the time limit; timed_out bool, only together with stop_requested_at; finished_at set exactly when not starting, running or waiting; check_at set exactly when starting, running or waiting; plan_id and user_id cascade | RUN-02 to 05, 11 to 21 |
| run_agents | id, user_id, model, revision int, agent_id, environment_id, timestamps | unique (user_id, model, revision); user_id cascades | the Claude agent and environment made once and reused |
| claude_routines | id, user_id, name, routine_id, token (encrypted), last_four, timestamps | name 1 to 80; routine_id like `trig_` and letters or digits; unique (user_id, routine_id) | RUN-24 |

Indexes: run_plans (next_at) where next_at is not null and deleted_at is null; runs (check_at) where check_at is not null; runs (user_id, starts_at).

## Types
```ts
type Power = 'claude' | 'openai' | 'claude_app'
type Repeats = 'never' | 'daily' | 'weekdays' | 'weekly'
type RunState = 'planned' | 'starting' | 'running' | 'waiting' | 'handed_over' | 'done' | 'failed' | 'stopped'
type Run = { id: string | null; planId: string; slotOn: string | null; startsAt: string; title: string; power: Power
             state: RunState; stopping: boolean; reason: { code: ReasonCode; message: string } | null }
type RunDetail = Run & { instructions: string; stopRequestedAt: string | null; model: string | null; result: string | null; url: string | null
                         startedAt: string | null; finishedAt: string | null; costCents: number | null; spendLimitCents: number | null }
type RunPlan = { id: string; title: string; instructions: string; power: Power; model: string | null; routineId: string | null
                 spendLimitCents: number | null; firstOn: string; startMinute: number; repeats: Repeats; nextAt: string | null }
type Routine = { id: string; name: string; routineId: string; lastFour: string }
type ReasonCode = 'missed' | 'overlap' | 'no_key' | 'no_routine' | 'key_refused' | 'no_credit' | 'rate_limited' | 'unavailable'
                | 'declined' | 'model_gone' | 'budget' | 'time_limit' | 'unknown_start' | 'ended_early' | 'stop_unconfirmed' | 'provider_trouble' | 'routine_refused' | 'other'
```
`id` is null only for a coming slot. A cancelled day is never sent.

Shared prop `runs: { powers: { id: Power; ready: boolean }[]; routines: { id: string; name: string }[] } | null`: null only when nobody is signed in; on the platform the plan decides what may be used.

## Routes
| Method and path | Body | Success | Failure |
|---|---|---|---|
| GET /runs?from=&to= | dates, at most 42 days | 200 { runs: Run[] } by startsAt | 422 |
| GET /runs/{id} | | 200 { run: RunDetail } | 404 |
| POST /runs/{id}/stop | | 200 { run }; also when it already ended | 404 |
| POST /runs/{id}/again | { key: uuid } | 201 { run }; same key: 200 | 404; 409 { code: "still_running" or "no_app" } |
| POST /run-plans | { key, title, instructions, power, model?, routineId?, spendLimitCents?, firstOn, startMinute, repeats } | 201 { plan }; same key: 200 | 422, also for a time that has passed |
| GET /run-plans/{id}, GET /run-plans/{key}?by=key | the second finds a plan by the key it was saved with | 200 { plan } | 404 |
| PATCH /run-plans/{id} | the fields that changed | 200 { plan } | 404; 422; 409 { code: "already_started" } for a run that does not repeat |
| DELETE /run-plans/{id}, POST /run-plans/{id}/restore | | 204; 200 { plan } | 404; 409 time_passed |
| DELETE /run-plans/{id}/days/{date}, POST .../days/{date}/restore | | 204; 200 { plan } | 404 not a coming day; 409 time_passed |
| POST /run-plans/{id}/start | { key: uuid } | 201 { run }; same key: 200 | 404; 409 { code: "still_running" or "no_app" } |
| GET /settings/runs | | page Settings, section runs, props runSettings: { routines: Routine[] } | |
| POST /settings/runs/routines | { name, routineId, token } | 201 { routine } | 422 |
| DELETE /settings/runs/routines/{id} | | 204 | 404 |

## The Power trait
```rust
trait Power {
    async fn find(&self, run: &Run) -> Result<Option<String>, Trouble>;   // a session made earlier for this run, by our run id in its metadata
    async fn prepare(&self, run: &Run) -> Result<String, Trouble>;        // make an empty session; does no work and costs nothing
    async fn was_sent(&self, run: &Run) -> Result<bool, Trouble>;         // did the work reach the session?
    async fn send(&self, run: &Run) -> Result<(), Trouble>;
    async fn look(&self, run: &Run) -> Result<Seen, Trouble>;
    async fn stop(&self, run: &Run) -> Result<(), Trouble>;
}
enum Trouble { No(Reason), Later, Unknown }  // refused for good; certainly not done, try later; cannot tell
enum Seen { Working, Waiting, Done { result, cost_cents }, Failed { reason, result, cost_cents }, Stopped { result, cost_cents } }
```
The routine has no session to follow: it implements a separate `fire(&Run) -> Result<Option<url>, Trouble>`; an address outside claude.ai is dropped, but the run did start.

## Decisions
- **Coming slots are worked out, not stored.** A row exists only once a slot is claimed or cancelled. Rejected: writing rows weeks ahead, which an edit, a zone change or a repeat without end would have to rewrite.
- **The unique (plan_id, slot_on) is what makes one slot start one run** (BR-RUN-03). Claiming inserts the row and moves `next_at` in one transaction, with the plan locked by `FOR UPDATE SKIP LOCKED`, so two server processes cannot both claim. A cancelled day is a row in state cancelled, so claiming it finds the place taken and moves on.
- **A run copies what it needs from its plan**, so later edits never change the past (BR-RUN-13).
- **Every step is short and leased.** A step takes the row with `lease_until = now + 60 s`, does at most a few HTTP calls of 15 seconds each, and stores the outcome only if it still holds the lease. A killed server leaves nothing but an expired lease; the next tick goes on from the stored state. Rejected: one long task per run, which a restart loses.
- **Start in two calls, never one.** First an empty session with our run id in its metadata, then the work. If the first call's answer is lost, `find` looks for the session; not finding it makes another, and an extra empty session does no work. `sent_at` is stored before the second call. If that call's answer is lost, `was_sent` asks the provider: yes means go on, no after 30 seconds means send again, and no answer for 10 minutes means `unknown_start`. OpenAI also gets the run id as Idempotency-Key.
- **A routine is one call that cannot be repeated.** `sent_at` is stored first. A clear refusal fails the run; a lost answer, a 5xx or a crash gives `unknown_start` and is never sent again (BR-RUN-03).
- **`Later` is retried for 10 minutes from the start time**, waiting 5, 10, 20, then 30 seconds; then the run fails as `unavailable`. Following a running session goes on through outages until the time limit.
- **Following is polling**: every 5 seconds for the first 5 minutes, then every 15. Webhooks need a public address, which a self-host copy often lacks.
- **Outcome.** Claude: idle with the newest `session.status_idle` stop_reason `end_turn` is done, `requires_action` is waiting, `budget_reached` is budget, `refusal` is declined, `retries_exhausted` is provider_trouble; `terminated` is done only if the last stop_reason was end_turn. OpenAI: the root turn decides (completed, failed, cancelled, waiting); a session in `budget_reached` is budget. An idle session alone proves nothing on either.
- **Stop** sets `stop_requested_at`; the driver sends the interrupt and shows "stopping" until the provider is idle. After 2 minutes without that the page says that the stop is not confirmed yet, and the driver keeps asking, every 30 seconds, for up to an hour after the stop; only then the run ends as failed, `stop_unconfirmed`, because it may still cost money (BR-RUN-31). While a stop is unconfirmed after 2 minutes, that plan's next run is recorded as overlapping. The time limit takes the same path and ends as stopped with reason `time_limit`.
- **Spending limit per run**, 2 dollars unless the person changes it, handed to the provider when the session is made (Claude `budget`, OpenAI `spend_control`). It can be passed slightly, by the request that was under way.
- **What a run can do**: the provider's own workspace and web access. No connection to Facedive until the connector milestone (BR-RUN-28), so it has nothing to ask about.
- **The work sent** is the person's instructions, after one line with the date, time and zone. They are the person's own words, so nothing in them is hidden or escaped.
- **Claude's agent and environment are made once per person and model** and kept in run_agents; `revision` goes up when our design of the agent changes. A 404 on them, which a key of another account also gives, removes the rows and makes them again.
- **A routine's token cannot be checked without starting the routine**, so Settings says that the first run is the check.
- **Clock changes**: a skipped time starts at the first minute after the gap (02:30 becomes 03:00), which is not Jiff's "compatible" rule (03:30); a repeated one takes the first (BR-RUN-11). When a person changes time zone, `next_at` of their plans is worked out again; a slot already claimed stays claimed.
- **The calendar polls** `GET /runs` for the days on screen: every 5 seconds while a run is live or due, otherwise at the next start on screen or after a minute, and never while the tab is hidden. Rejected: SSE per page, which holds a connection open all day for a few changes.
- **A run is drawn 30 minutes tall** at its start. It has no planned length, and its real one is in the open run.
- **Not built yet:** the ChatGPT plan (needs the public repository and OpenAI's terms on unattended use confirmed) and the "what is due now" runner (needs our connector).

## Provider calls
Claude, base `https://api.anthropic.com`, headers `x-api-key`, `anthropic-version: 2026-10-21`, `anthropic-beta: managed-agents-2026-04-01`:
- once: `POST /v1/environments {"name","config":{"type":"cloud","networking":{"type":"unrestricted"}}}` -> `id`; `POST /v1/agents {"name","model","system","tools":[{"type":"agent_toolset_20260401","default_config":{"permission_policy":{"type":"always_allow"}}}]}` -> `id`
- `POST /v1/sessions {"agent","environment_id","title","metadata":{"run_id"},"budget":{"type":"limit","max_list_cost":{"amount":"200","currency":"USD"}}}` -> `id`, `status` (idle, running, rescheduling, terminated)
- find: `GET /v1/sessions?agent_id=&created_at[gte]=&limit=100`, match `metadata.run_id` ourselves
- send: `POST /v1/sessions/{id}/events {"events":[{"type":"user.message","content":[{"type":"text","text"}]}]}`; was sent: `GET .../events?types[]=user.message`
- look: `GET /v1/sessions/{id}` (`usage.list_cost.amount` is cents as text, may be absent); `GET .../events?types[]=session.status_idle&order=desc&limit=1` -> `data[0].stop_reason.type`; text: `types[]=agent.message&order=desc`, the `text` blocks after the last user.message
- stop: `{"events":[{"type":"user.interrupt"}]}`; an interrupted session also ends in end_turn, so whether we interrupted decides
- page: `https://platform.claude.com/workspaces/default/agents/sessions/{id}`, right only for the default workspace

Claude routine: `POST /v1/claude_code/routines/{routine_id}/fire {"text"}`, `Authorization: Bearer {token}`, same version header -> `claude_code_session_url`. 400 paused or bad, 401, 403, 404, 429.

OpenAI, base `https://api.openai.com/v1`, headers `Authorization: Bearer`, `OpenAI-Beta: agents=v1`:
- `POST /agents/sessions {"agent":{"model","instructions","tools":[{"type":"web_search"}]},"environment":{"type":"openai_hosted"},"metadata":{"run_id"},"spend_control":{"limit":200},"stream":false}` -> `id`
- find: `GET /agents/sessions?metadata[run_id]=`
- send: `POST /agents/sessions/{id}/events`, header `Idempotency-Key`, `{"events":[{"type":"agent.session.input.message","input":[{"type":"message","role":"user","content":[{"type":"input_text","text"}]}]}]}` -> 202; was sent: any turn exists
- look: `GET /agents/sessions/{id}` (`status`, `spend_control.consumed` in cents); `GET .../turns?order=desc&limit=20`, root turn has `subagent_id` null: queued, in_progress, waiting, completed, failed (`error.code`), cancelled; text: `GET .../turns/{turn}/items`, type message, role assistant, phase not commentary, `output_text` parts
- stop: `{"events":[{"type":"agent.session.input.cancel"}]}`

These shapes come from the bundled Claude reference and from the official SDKs (anthropic 2.25.0, openai 3.76.1), read on 2026-12-26. None has been tried against a real account.
- **What the driver adds** (`src/runs/driver/`: `mod` tick and workers, `claim`, `step`): a 5xx while sending is `Unknown`, so it asks `was_sent` before sending again; only a 429 or a refused connection is `Later`, tried again after 5, 10, 20, then 30 s and given up as `unavailable` after 10 minutes. `check_at` always means the next look; `stop_requested_at` and `interrupts` hold the stop. A slot waits for a run from before an outage to be closed instead of failing as `overlap`. A run claimed but never sent and over an hour late fails as `missed`. Before giving up on the time limit it asks at least 5 times.
- **A started run is never let go early** (BR-RUN-31): once work was sent, a refusal while looking or confirming counts as no answer. It is followed and interrupted until the limits, then ends as `stop_unconfirmed` or `unknown_start`, which both warn about cost. Removing a key or routine a live run uses answers 409 `key_in_use` or `routine_in_use` with a sentence naming the run (BR-RUN-32).
- **At most 5 of the 8 workers follow sent runs**, so a provider that hangs cannot hold up starts elsewhere.
- **Provider calls follow no redirects**, and money trouble is read from the provider's error code. The one exception is Anthropic's "Your credit balance is too low", which comes without a code.
- **A due slot stays listed and kept until it is claimed**, whatever is edited meanwhile. A save repeated with the same key and other content answers 409 with the stored plan, and the form turns it into an edit.
- **Run now on a plan that does not repeat takes its slot**, and keeps the key as well: the same key answers 200 with that run, also after it ended; another key while it works answers 409 `still_running`.
- **A routine's 429 is tried again** like the others, because nothing was started; its limit is hourly (30 for each routine, 100 for each account), so it can still end as unavailable. Every other doubtful answer from a routine is final.
- **A key is replaced under a working run only when the new key can see that run's session.** Otherwise 409 `key_in_use`, as for removing it (BR-RUN-32).
- **Undo of a cancelled run brings back a slot that passed less than an hour ago**; it then starts late, as after an outage (BR-RUN-16). Older ones answer 409 `time_passed`.
- **At most 3 workers follow runs of one provider**, so one that hangs delays nobody else.
