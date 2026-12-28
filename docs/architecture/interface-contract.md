Rev: 9 | Updated: 2026-12-26

# Interface contract

Server: Laravel Rust 0.5.0 (crate `laravel-rust`), pinned exactly. Pages: Inertia with React and TypeScript. All routes are session-based with CSRF protection. The signed-in person comes from the session, never from the request.

## Configuration
| Name | Values | Meaning |
|---|---|---|
| FACEDIVE_MODE | platform, self-host | required; the server refuses to start on anything else |
| FACEDIVE_OPEN_SIGNUP | true, false (default) | self-host only: allow sign-up after the first person |
| FACEDIVE_TRUSTED_PROXIES | comma-separated addresses or networks; empty by default | the reverse proxies whose forwarded address and scheme are believed. Unset behind a proxy, everyone shares one sign-in limit |

## Pages (GET, Inertia)
| Path | Page | Props beside the shared ones |
|---|---|---|
| / | Landing when signed out; redirect to /calendar when signed in | none |
| /login, /register, /forgot-password, /reset-password | auth/Login, auth/Register, auth/Forgot, auth/Reset | register: signupOpen |
| /calendar?week=YYYY-MM-DD&view=calendar\|list | Calendar | loadedAt: string, weekStart, today, tasks: Task[], events: Event[], listTasks: Task[], moreDone: string \| null, limit: Limit \| null |
| /settings/{section} | Settings; section is appearance or account | none |

Shared props on every page: `mode`, `user: { id, name, email, timezone, accent, plan } | null` (plan is null in self-host), `flash: { status: string | null }`.

## Types
```ts
type Tag = 'work' | 'personal' | 'admin' | 'health'
type Task = { id: string; title: string; status: 'todo' | 'done'; dueOn: string | null; startMinute: number | null; durationMinutes: number | null; tag: Tag | null; doneAt: string | null }
type Event = { id: string; title: string; startsAt: string; endsAt: string; source: 'own' | 'google' }
type Limit = { used: number; max: number }
type Accent = 'white' | 'blue' | 'red' | 'orange' | 'green' | 'purple' | 'pink'
```

## Actions (JSON)
| Method and path | Body | Success | Failure |
|---|---|---|---|
| POST /tasks | { key: uuid, title, dueOn?, startMinute?, durationMinutes?, tag? } | 201 { task, limit }; same key again: 200 with the same task | 422 validation; 409 { code: "task_limit", message } |
| PATCH /tasks/{id} | any Task field except id; null clears | 200 { task } | 404, 422 |
| DELETE /tasks/{id} | | 204 | 404 |
| POST /tasks/{id}/restore | | 200 { task } | 404 |
| GET /tasks/done?before={moreDone} | | 200 { tasks: Task[], moreDone: string \| null } | 422 on a cursor we did not give |
| POST /events | { key: uuid, title, startsAt, endsAt } | 201 { event } | 422 |
| PATCH /events/{id}, DELETE /events/{id}, POST /events/{id}/restore | as tasks | as tasks | 404, 422; 403 when source is google |
| PATCH /settings/appearance | { accent } | 200 { accent } | 422 |
| PATCH /settings/account | { name?, timezone? } | 200 { user } | 422 |
| POST /login, /register, /logout, /forgot-password, /reset-password | form fields | redirect | form errors |

Another person's item answers 404, the same as one that does not exist (ACC-08). Validation errors are `{ message, errors: { field: string[] } }`.

`Accent` is `white` until a person picks another (BR-APP-01). The server puts it on the root as `data-accent`, and `white` for anyone signed out.

Responses are shaped only in `src/http/payloads/`, which mirrors `resources/js/types.ts`. 
## Decisions
- **`loadedAt` differs on every full load of the calendar.** The browser keeps its old lists when a reply holds equal ones, so equal lists cannot say that the server was asked again. `loadedAt` can, and the store compares only that. A visit that asks for `weekStart` alone does not get it.
- **Links in emails start with `APP_URL`,** never with the host of the request, which a stranger can choose. A public installation sets `APP_ENV=production`, `APP_DEBUG=false` and `APP_URL`.
- **The sign-in page, sign-in and sign-up clear the browser's page history,** as sign-out does: a session can also end by itself, and Back must not show it.
- **The reset link is `/reset-password#token=...&email=...`.** The part after `#` is never sent to a server, so the token cannot reach request logs, error lines or a referrer. The page reads it, removes it from the address bar and sends it in the POST body. Rejected: the token in the path, which the framework prints in its request log.
- **A closed sign-up is a form error on email**, so the page shows it beside the field.
- **Emails stop at 190 characters**, the length the reset store can key on.
- **The sign-in limit counts per fixed minute in our own code.** The framework's throttle gives a try back every 12 seconds, which breaks BH-ACC-10.
- **Clearing a length while a start time stays sets it back to 60 minutes**, as TSK-04 says; it is not an error.
- **A repeated create key whose task has been removed for good answers 404.** The key stays used. Events have no such record: after the 30 days their key is free again, which harms nobody because no limit counts events.
- **`listTasks` is every unfinished task plus the 50 done last.** `moreDone` is an opaque cursor for the next 50, newest first, null when there are none (BH-TSK-18).
- **A repeated create key answers with the stored task even when the content differs.** The page compares it with what it sent and saves the difference with a PATCH. A stored task or event that is deleted answers 404.
- **Dates outside 1900-01-01 to 2199-12-31 are refused** in bodies (422), for tasks and, by the person's local date, for events; in `?week=` they fall back to this week.
- **Inertia history is encrypted and cleared on sign-out, and signed-in pages are sent `no-store`**, because the first page's data also sits in the page source. So Back never shows a signed-out person's pages. Browsers only offer that encryption on HTTPS and localhost; the README says so for self-host.
- **/reset-password works while signed in**, so a link opened on a signed-in device still does its job.
- **A change sends only the fields the person changed**, so an open panel never undoes a change made elsewhere.
- **Restoring something that is not deleted answers 200 with it**, so a double click on Undo is harmless.
- Calls to `/tasks`, `/events` and `/settings/*` send `Accept: application/json`; without it, errors come back as pages.
