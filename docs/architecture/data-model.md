Rev: 4 | Updated: 2026-12-26

# Data model

PostgreSQL. Identifiers shown outside the server are UUIDv7. All moments are `timestamptz` in UTC. The agent's tables are in agent.md.

| Table | Fields | Constraints | Serves |
|---|---|---|---|
| users | id, name, email, password, remember_token, timezone, plan, accent, timestamps | unique on lower(email); emails are lowercased before they are stored or looked up; accent in white, blue, red, orange, green, purple, pink, default white (accounts on blue, the old default, were moved to white once); plan in basic, pro, default basic; timezone not null | ACC-04, 05, 13, APP-01 |
| tasks | id, user_id, title, status, done_at, due_on date, start_minute smallint, duration_minutes smallint, tag, deleted_at, timestamps | title length 1 to 200; status in todo, done; done_at set exactly when done; start_minute 0 to 1435 and only with due_on; duration 5 to 1440 and set exactly when start_minute is set; start_minute + duration_minutes at most 1440; tag in the four names or null; user_id cascades | TSK-01 to 07, 12 |
| task_creations | id, user_id, idempotency_key uuid, task_id, created_on_local_month char(7), created_at | unique (user_id, idempotency_key); user_id cascades; no foreign key to tasks, so it outlives them | TSK-08, 09, 17 |
| events | id, user_id, idempotency_key uuid, title, starts_at, ends_at, source, deleted_at, timestamps | unique (user_id, idempotency_key); ends_at after starts_at; title length 1 to 200; source in own, google; user_id cascades | EVT-01, 02 |

Sessions, jobs and cache use the framework's own tables (sessions is a hand-written migration, because the framework's version expects numeric user ids). Password reset tokens live in the cache table.

```mermaid
erDiagram
  users ||--o{ tasks : owns
  users ||--o{ events : owns
  users ||--o{ task_creations : "counts for"
```

## Decisions
- **A task stores a local date and minute, an event stores a moment.** Tasks follow the person's clock (TSK-06); meetings follow the world's (EVT-02). One shared column would break one of the two rules. Rejected: a single `starts_at` for both.
- **The monthly count is its own append-only table.** Counting rows in `tasks` would give places back on delete (TSK-09). The count and the insert happen in one transaction holding a lock on the person's row, so two requests at the limit cannot both pass.
- **The limit applies only when mode is platform and plan is basic.** Self-host never reads the plan.

## Queries that matter
| Query | Index |
|---|---|
| a person's tasks in a week | tasks (user_id, due_on) where deleted_at is null |
| a person's unfinished tasks for the list | tasks (user_id, status, due_on) where deleted_at is null |
| a person's events overlapping a week | events (user_id, starts_at) where deleted_at is null |
| this month's count | task_creations (user_id, created_on_local_month) |
| done tasks, latest first | tasks (user_id, done_at desc, id desc) where deleted_at is null and status = done |

Enforced outside the database, by code and a test: ACC-07, ACC-08, TSK-08, TSK-10, TSK-11.
