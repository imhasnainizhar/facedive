Rev: 6 | Updated: 2026-12-27

# Memory and the drafted week: contract, data and design

Serves rules/memory.md. Self-host only for now, behind the same gate as the agent.

## Data
| Table | Fields | Constraints | Serves |
|---|---|---|---|
| memories | id, user_id, kind, text, happened_on date, source, turn_id, key uuid, created_at, updated_at | kind in preference, episode; happened_on set exactly for an episode; text 1 to 300; source in chat, person, and person once the person edited it; unique (user_id, key); turn_id set null when the chat goes; user_id cascades | MEM-02, 05, 09 |
| online_hours | user_id, day date, hours int | primary key (user_id, day); hours is a bit for each hour, 0 to 2^24-1 | MEM-03 |
| suggestions | id, user_id, turn_id, task_id null, title, due_on, start_minute, duration_minutes, tag, why, state, change_id null, created_at | state in open, accepted, dismissed; same limits as tasks; why 1 to 120; unique (user_id, task_id) where open; user_id, turn_id and task_id cascade | MEM-16 to 21 |
| users (added) | learns bool default true, uses_memory bool default true | | MEM-02, 14 |
| ai_chats (added) | learned_until timestamptz, learning_until timestamptz (lease), learning_tries, learn_after timestamptz (wait before a retry) | | MEM-12 |
| ai_turns (added) | known text (memories and habits, apart from context), draft_first date, draft_last date | both draft dates or neither | MEM-12, 16 |

Habits are not stored; they are worked out from the last 56 days when needed.

## Types and routes
```ts
type Memory = { id: string; kind: 'preference' | 'episode'; text: string; happenedOn: string | null; source: 'chat' | 'person'; updatedAt: string }
type Habit = { text: string; basis: string }          // "Usually plans work between 09:00 and 17:30", "from 41 tasks and events"
type Suggestion = { id: string; taskId: string | null; title: string; dueOn: string; startMinute: number; durationMinutes: number; tag: Tag | null; why: string }
```
| Method and path | Body | Success |
|---|---|---|
| GET /settings/memory | | page Settings, section memory, props memorySettings: { memories, habits, learns, uses, online }; online says that hours online are kept, so there is something to delete |
| POST /memories; PATCH, DELETE /memories/{id}; DELETE /memories | POST: { key, kind, text, happenedOn? }; PATCH the same without key | 201/200 { memory }; 204 |
| PATCH /settings/memory | { learns?, uses? } | 200 |
| POST /online | | 204; the browser calls it at most every 10 minutes while the page is visible and was used |
| POST /week-draft | { weekStart } | 201 { chat, turn }: a normal agent turn whose message is "Plan my week"; 409 as POST /agent/turns |
| GET /suggestions?from&to | | 200 { suggestions } |
| POST /suggestions/accept, /dismiss | { ids } | 200 { changes, left } ; 200 |

A turn gains `draftWeek: string | null`, the first day of its draft; Try again on it posts /week-draft. A turn's parts gain `{ kind: 'memory'; memory: { id, text, forgotten: boolean } }`.

## Decisions
- **Learning from chats is one separate, small request after the chat has been quiet for 5 minutes**, with the chat's own model and only the turns after `learned_until`. It may add, change or remove at most 5 memories through typed output. One chat of a person is read at a time, so "forget that" sees every note made before it. Rejected: a "remember" tool inside the answer, which slows every answer and is easy to steer from a title. Asking in so many words ("remember that...") is handled by the same pass.
- **Only the person's own messages are given to that request**, not titles, tool results or run results, so nothing else can plant a memory (MEM-07). The rules on what is never kept are in its instructions, and keys or card numbers are also refused by pattern in code.
- **Lessons follow the order of what was said, not of the chats.** Notes carry their date, a lesson from older words cannot change a newer note, and a removal marks older words in the other chats as read.
- **With use turned off the learning request carries no notes**, so it can only add.
- **A draft's own chat counts as read**, because its only message was written by Facedive.
- **`learned_until` only moves forward**, also when a memory is deleted, so old words are never read again (MEM-12).
- **Chats from before memory existed count as read**, so the update costs nobody a request.
- **Habits are counted in SQL**, the hours online included. Finishing times and lengths count each day once, so one busy morning is no habit. Free, instant, explainable, and works without a key.
- **Memories travel in the turn's `context`**, never in the instructions, kept apart from the rest of it, so earlier turns replay identically. Deleting or editing a memory, or turning use off, cuts that part from the person's earlier turns; the next message then costs the provider's cache once (MEM-12). All preferences, episodes of the last 90 days and the habits, at most 6,000 characters.
- **The draft is an agent turn with three tools only: `get_schedule`, `find_tasks` and `suggest_times`.** The tools that change things refuse in it, and `suggest_times` exists nowhere else. The server checks every suggestion (free, future, person's own unfinished task without a time) and sends refusals back to the model. The tool writes only `suggestions`; accepting goes through the planner and `ai_changes`. Several calls in one turn add up; a new draft replaces the open ones. A suggestion that no longer fits is hidden, counted in `left`, and comes back if its time is free again.
- **The scheduler of runs already gives us a tick**; the learning pass uses a second one, leased the same way.
- **A suggestion belongs to the turn that made it**, so an accepted one is recorded in `ai_changes` under that turn and can be undone in its chat. Deleting the chat removes its open suggestions.
- **The learning pass is leased by `learning_until`.** Only a killed server leads to a second try; a rate limit or an outage is tried twice more, 10 minutes apart. Any other failure moves `learned_until` on at once, because missing one memory is better than paying again and again.
- **What was learned is stored only if `learned_until` has not moved meanwhile**, so a memory deleted during the request does not come back (MEM-12).
