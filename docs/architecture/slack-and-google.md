Rev: 8 | Updated: 2026-12-27

# Slack, Google Calendar and Google Drive: contract, data and design

Serves rules/slack-and-google.md. Facts were read on 2026-12-27 from Google's discovery documents and both companies' SDKs; nothing was tried on real accounts.

## Shape
```
Google:  tick ─► account whose next_sync_at has passed, leased ─► push our waiting changes ─► pull what changed since the last token
Slack:   POST /slack/command, /slack/interact ─ signature ─► the linked person ─► planner ─► answer within 3 s
         tick ─► people whose plan is due ─► one message to that person
Drive:   Google's picker in the browser ─► name, kind and link ─► POST /tasks/{id}/files
```
| Module | Owns |
|---|---|
| `src/google/oauth.rs` | connect, refresh, revoke: Google's token for one person |
| `src/google/calendar.rs` | the calls to Calendar and their shapes |
| `src/google/sync.rs` | push, pull, what wins |
| `src/slack/{oauth,signature,command,parse,link,plan}.rs` | connect, trust, adding tasks, reading day and time, one person's connection, the daily plan |
| `src/planner/files.rs` | files attached to a task |

## Configuration
`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`; for Drive also `GOOGLE_PICKER_KEY`, `GOOGLE_PROJECT_NUMBER`; `SLACK_CLIENT_ID`, `SLACK_CLIENT_SECRET`, `SLACK_SIGNING_SECRET`. A group is complete or empty; half a group refuses to start. Without a group its connection says what is missing (self-host) or is not shown (platform). `FACEDIVE_GOOGLE_STAND_IN_URL` and `FACEDIVE_SLACK_STAND_IN_URL` only with `APP_ENV=local`.

## Data
| Table | Fields | Constraints | Serves |
|---|---|---|---|
| google_accounts | user_id, google_sub, email, access (encrypted), refresh (encrypted), expires_at, sync_token, full_sync_at, next_sync_at, synced_at, lease_until, trouble, connected_at | primary key user_id; trouble in access_lost, unavailable or null | EXT-02, 03 |
| events (added) | google_id, google_etag, google_link, all_day bool, editable bool, read_only_why null, push null, push_tries, tried_at null | unique (user_id, google_id); push in create, change, delete; read_only_why in repeats, guests, not_yours, birthday, only when not editable; an all-day event starts and ends at midnight in the person's zone (a trigger, because the zone is on users) | GOO-02 to 07 |
| slack_workspaces | id, team_id, team_name, bot_user_id, token (encrypted), created_at | unique team_id | SLK |
| slack_links | user_id, workspace_id, slack_user_id, plan_minute null, plan_next_at null, trouble | primary key user_id; unique (workspace_id, slack_user_id); plan_minute 0 to 1439; plan_minute and plan_next_at both or neither; trouble in access_lost | SLK-03, 04 |
| slack_receipts | key text, task_id, created_at | primary key; kept a day | SLK-06 |
| task_files | id, task_id, drive_id, name, mime, link, created_at | unique (task_id, drive_id); name 1 to 300; link starts with https:// and is on google.com; cascades | DRV-01 |

## Types and routes
```ts
type Event = ... & { allDay: boolean; editable: boolean; link: string | null }
type TaskFile = { id: string; name: string; mime: string; link: string }      // Task gains files: TaskFile[]
type Integrations = { google: { ready: boolean; email: string | null; trouble: boolean; unavailable: boolean; syncedAt: string | null }
                     drive: { ready: boolean; pickerKey: string; projectNumber: string; clientId: string } | null
                     slack: { ready: boolean; team: string | null; trouble: boolean; planMinute: number | null } }
```
| Method and path | Body | Success | Failure |
|---|---|---|---|
| GET /settings/connections | | page Settings, section connections, props connectionSettings: Integrations | |
| GET /google/connect, /google/callback | | to Google and back to Settings | back to Settings with a sentence |
| DELETE /google | | 204 | |
| POST /google/sync | | 202 `{ told: string[] }`: the calendar asks on opening and every 40 seconds while in use, and shows each sentence once | |
| GET /slack/connect, /slack/callback; DELETE /slack | | the same | |
| PATCH /slack | { planMinute: number or null } | 200 | 422 |
| POST /slack/command, /slack/interact | Slack's form | 200 with a private answer | 401 on a bad signature |
| POST /tasks/{id}/files, DELETE /tasks/{id}/files/{file} | { driveId, name, mime, link } | 201 { file }, 200 when it is already there; 204 | 404, 422, 409 too_many, 403 on Basic |

PATCH /events/{id} may also carry `seen`: values of the event when the panel was opened, for each sent field, and for both its start and its end when either changes. Every field in `seen` is checked. When a Google-linked event (one with an etag) now holds something else, and it is not what was sent, nothing is saved: 409 `{ code: "changed_in_google", item }`. The page shows `item` and keeps what was typed in the other fields (GOO-06).

## Without Pro (platform, BR-PLN-02, 07)
Ask through `User::limits_on()` and the paid check of billing. In self-host none of this applies.

| Thing | On Basic |
|---|---|
| Connecting Google or Slack | back to Settings with a sentence that Pro is needed; nothing is stored |
| POST /google/sync, PATCH /slack | 403 `pro_only` |
| Disconnecting either | allowed |
| Reading from and writing to Google | rests: the account is skipped, no trouble is set, waiting pushes stay. Back on Pro it goes on by itself, pushes first |
| Events that came from Google | stay visible as they are |
| Slack command and shortcut | a private answer that Pro is needed; no task is made |
| Daily plan in Slack | not sent and not made up for later; the chosen time is kept |
| Settings | the connection is shown as paused, with Disconnect |

## Decisions
- **We ask Google for `calendar.events` only**, with offline access, and use the calendar called `primary`, so no list of calendars is needed. The email comes from the id token (`openid email`).
- **Polling, no push channels.** Channels need a public https address and expire; polling with a sync token is one small request. An open calendar asks every 40 seconds, and each ask makes the account due at once (`next_sync_at` = now); otherwise it is read every 15 minutes.
- **Push before pull, in one leased step.** A planner change to an event sets `push` in the same transaction, so nothing is lost when Google is down. Pushing tries again after 1, 5, 15 and then 60 minutes.
- **Our event's Google id is its own UUID without hyphens**, which Google allows. A create whose answer was lost gives 409 and becomes a change, so there are never two (GOO-07).
- **Changes carry `If-Match` with the last etag.** 412 means that Google's copy moved: we read it, keep it and tell the person (GOO-06). Every write sends `sendUpdates=none` (GOO-08).
- **Repeating events are read as single days** (`singleEvents=true`), and are not editable here.
- **A refusal by Google that we don't know (403) only rests the account.** After 24 hours of it since the last good reading the account is `unavailable`, never `access_lost`, because connecting again would not help. `ASSUMED 2026-12-27`
- **410 on the sync token means reading everything again**; what is no longer there is removed in the same transaction. A full read also runs once a week, because the window of a year moves.
- **A new time zone reads everything from Google again**, so all-day events keep their dates. Only Google's events can be all-day.
- **Titles longer than 200 characters are cut; an empty one becomes "(No title)".** Neither is ever pushed back.
- **Slack's own support in the framework covers only buttons**, so signature, command and shortcut are ours: `v0=` HMAC-SHA256 over `v0:{timestamp}:{raw body}`, 5 minutes, constant time.
- **Slack scopes: `commands`, `chat:write`.** The plan goes to the person's id with `chat.postMessage`. Tokens are taken as lasting; a Slack app with token rotation on is refused at connecting, with a sentence.
- **The Slack person is the one Slack itself names in the answer to connecting**, never a name typed in. The last link of a workspace to go also revokes its token.
- **Each workspace is asked about once a day with `auth.test`**, so a connection that Slack ended shows as lost without waiting for the next plan. `cache::add` keeps it to once a day. A token that can no longer be read counts as lost too; it never breaks the page.
- **Up to 8 plans are sent at once**, so one slow workspace does not hold up the rest.
- **A command's receipt is Slack's trigger id**, written with the task in one transaction.
- **Every change after an event's first reads Google's copy first**, so what was changed there meanwhile wins (GOO-03). Our own writes leave a hash in the event's private property `facedive`; it tells them apart from a change made in Google.
- **Sentences for the person (`told`) wait in the cache for 30 days.** Losing the cache loses them, never an event.
- **Our own sign-in with Google (PKCE)** instead of the framework's Google login, which always asks for the profile as well.
- **A connection that was started waits in the cache**, per company, person and `state`, for 10 minutes and is taken once. Not in the session: a request running beside it saves the session too and would drop it.
- **Two Facedive accounts on one Google account**: disconnecting one probably ends the access of the other, because Google revokes by person and app. Accepted; the other is told that access was lost.
- **Drive needs no token on our server.** The picker runs in the browser with the scope `drive.file`, and we store only what was picked. Rejected: reading files on the server, which nobody asked for yet.
- **Names of files, events and Slack messages are data**, shown as text and given to the agent like titles.
