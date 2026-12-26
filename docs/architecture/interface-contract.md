Rev: 2 | Updated: 2026-12-26

# Interface contract, milestone 1

Server: Laravel Rust 0.5.0 (crate `laravel-rust`), pinned exactly. Pages: Inertia with React and TypeScript. All routes are session-based with CSRF protection. The signed-in person comes from the session, never from the request.

## Configuration
| Name | Values | Meaning |
|---|---|---|
| FACEDIVE_MODE | platform, self-host | required; the server refuses to start on anything else |
| FACEDIVE_OPEN_SIGNUP | true, false (default) | self-host only: allow sign-up after the first person |

## Pages (GET, Inertia)
| Path | Page | Props beside the shared ones |
|---|---|---|
| / | Landing when signed out; redirect to /calendar when signed in | none |
| /login, /register, /forgot-password, /reset-password/{token} | auth/Login, auth/Register, auth/Forgot, auth/Reset | register: signupOpen |
| /calendar?week=YYYY-MM-DD&view=calendar\|list | Calendar | weekStart, today, tasks: Task[], events: Event[], listTasks: Task[], limit: Limit \| null |
| /settings/{section} | Settings; section is appearance or account | none |

Shared props on every page: `mode`, `user: { id, name, email, timezone, accent, plan } | null` (plan is null in self-host), `flash: { status: string | null }`.

## Types
```ts
type Tag = 'work' | 'personal' | 'admin' | 'health'
type Task = { id: string; title: string; status: 'todo' | 'done'; dueOn: string | null; startMinute: number | null; durationMinutes: number | null; tag: Tag | null }
type Event = { id: string; title: string; startsAt: string; endsAt: string; source: 'own' | 'google' }
type Limit = { used: number; max: number }
type Accent = 'blue' | 'red' | 'orange' | 'green' | 'purple' | 'pink'
```

## Actions (JSON)
| Method and path | Body | Success | Failure |
|---|---|---|---|
| POST /tasks | { key: uuid, title, dueOn?, startMinute?, durationMinutes?, tag? } | 201 { task, limit }; same key again: 200 with the same task | 422 validation; 409 { code: "task_limit", message } |
| PATCH /tasks/{id} | any Task field except id; null clears | 200 { task } | 404, 422 |
| DELETE /tasks/{id} | | 204 | 404 |
| POST /tasks/{id}/restore | | 200 { task } | 404 |
| POST /events | { key: uuid, title, startsAt, endsAt } | 201 { event } | 422 |
| PATCH /events/{id}, DELETE /events/{id}, POST /events/{id}/restore | as tasks | as tasks | 404, 422; 403 when source is google |
| PATCH /settings/appearance | { accent } | 200 { accent } | 422 |
| PATCH /settings/account | { name?, timezone? } | 200 { user } | 422 |
| POST /login, /register, /logout, /forgot-password, /reset-password | form fields | redirect | form errors |

Another person's item answers 404, the same as one that does not exist (ACC-08). Validation errors are `{ message, errors: { field: string[] } }`.

Responses are shaped only in `src/http/payloads.rs`, which mirrors `resources/js/types.ts`. The reset page reads its token from the URL.
