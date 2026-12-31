Rev: 8 | Updated: 2026-12-28

# The AI agent: contract, data and design

Serves rules/ai-agent.md. General conventions (session, CSRF, JSON, 404 for another person's item, error shape) are in interface-contract.md and hold here too.

## Shape
```
browser ── POST /agent/turns ──► stores the turn, starts the runner, answers at once
browser ◄─ GET  /agent/turns/{id}/events (SSE: whole turn, again and again) ── watch channel ◄── runner ──► provider
                                                                                                   │
                                                              tools ──► planner actions ──► tasks, events, ai_changes
```
| Module | Owns |
|---|---|
| `src/planner/{tasks,events}.rs` | the only code that creates, edits, deletes and restores an item; handlers and tools both call it |
| `src/agent/item.rs` | a task or an event as one thing: its fields, comparing them, and the sentences about it |
| `src/agent/changes.rs` | `ai_changes`: record for a `Source` (a turn or a connection), undo, undo all, answer a delete question, the changes with their items as they are now |
| `src/agent/tools.rs` | the tools the model sees; every one takes the person from the running agent, never from an argument |
| `src/agent/input.rs` | what a person sent with a turn, checked |
| `src/agent/run.rs` | one turn from start to end: stream, checkpoints, stop, failure, history |
| `src/agent/prompt.rs` | the instructions and the context sent with a message |
| `src/agent/notice.rs` | what went wrong, from a provider's error to our code; what the agent is doing now |
| `src/agent/refusal.rs` | the 409 answer with a code, and the refusal a tool words for the model |
| `src/agent/actions.rs` | what the chat's and the connector's tools share: reading arguments, doing the change and recording it |
| `src/agent/providers.rs`, `providers/catalog.rs` | keys, key check, model lists, the provider object for a turn |
| `src/http/handlers/{agent,ai_settings}.rs` | HTTP only |
| `resources/js/features/agent/` | the panel |
| `resources/js/features/settings/AiPane.tsx` | Settings > AI models |

## Configuration
| Name | Meaning |
|---|---|
| FACEDIVE_LOCAL_AI_URL | self-host only, empty by default: base address of an OpenAI-compatible server, for example `http://localhost:11434/v1`. Offered to everyone on the installation as provider `local` (AGT-31) |

## Types
```ts
type Provider = 'anthropic' | 'openai' | 'google' | 'local'
type Model = { provider: Provider; id: string; name: string }
type Chat = { id: string; title: string; model: Model; updatedAt: string }
type Turn = { id: string; chatId: string; message: string; status: 'running' | 'done' | 'stopped' | 'failed'
              activity: string | null; parts: Part[]; notice: { code: NoticeCode; message: string } | null; createdAt: string }
type Part = { kind: 'text'; text: string } | { kind: 'change'; change: Change }
type Change = { id: string; action: 'add' | 'edit' | 'delete'; itemKind: 'task' | 'event'; itemId: string; title: string; detail: string
                state: 'asked' | 'applied' | 'undone' | 'kept'; undoable: boolean; item: Task | Event | null }
type NoticeCode = 'key_refused' | 'no_credit' | 'rate_limited' | 'unavailable' | 'declined' | 'too_long'
                | 'model_gone' | 'no_key' | 'step_limit' | 'length_limit' | 'interrupted' | 'other'
type ProviderState = { id: Provider; connected: boolean; lastFour: string | null }
```
`detail` is a short sentence in the person's own clock, made by the server: "Tue 29 Dec, 09:00 to 10:00", "Moved from Mon 28 Dec, 14:00 to Tue 29 Dec, 09:00". `item` is the item as it is now, null when it is deleted.

## Shared prop
`agent: { ready: boolean; model: Model | null } | null` on every signed-in page. Null for a Basic person on the platform (AGT-34), who gets 403 `pro_only` from sending a turn, listing models and choosing one; the other routes below stay open to them, except the two key routes, which answer 404 to everyone on the platform (billing.md, "Where the plan is asked"). `ready` means at least one key or the local server; `model` is the default model.

## Routes
| Method and path | Body | Success | Failure |
|---|---|---|---|
| POST /agent/turns | { key: uuid, chatId?: uuid, message, model?: { provider, id } } | 201 { chat, turn }; same key again: 200 with the same turn | 422; 404 chat; 409 { code: "busy" \| "no_key" \| "no_model", message } |
| GET /agent/turns/{id}/events | | SSE. Every event is `turn` with a whole Turn as JSON; the last has a status other than running, then the stream closes | 404 |
| POST /agent/turns/{id}/stop | | 200 { turn }; also when it already ended | 404 |
| POST /agent/turns/{id}/undo | | 200 { changes: Change[], left: number, leftTitles: string[] }: the ones undone now, and how many and which could not be because the item changed since or 30 days passed | 404 |
| POST /agent/changes/{id}/undo | | 200 { change } | 404; 409 { code: "changed_since" \| "too_old", message } |
| POST /agent/changes/{id}/answer | { delete: boolean } | 200 { change }; same answer again: 200 unchanged | 404; 409 { code: "answered", message } on the opposite answer |
| GET /agent/chats | | 200 { chats: Chat[] }, latest first, 50 | |
| GET /agent/chats/{id} | | 200 { chat, turns: Turn[] } | 404 |
| DELETE /agent/chats/{id} | | 204; a running turn is stopped first | 404 |
| GET /agent/models | | 200 { models: Model[], failed: { provider, message }[] } | |
| GET /settings/ai | | Inertia page Settings, section ai, props ai: { providers: ProviderState[], localServer: boolean } | |
| PUT /settings/ai/keys/{provider} | { key } | 200 { provider: ProviderState, model: Model \| null } | 422 refused by the provider or empty; 502 { message } provider not reachable |
| DELETE /settings/ai/keys/{provider} | | 200 { provider: ProviderState, model: Model \| null } | |
| PATCH /settings/ai | { provider, id } | 200 { model } | 422 |

## Data
| Table | Fields | Constraints | Serves |
|---|---|---|---|
| ai_keys | id, user_id, provider, secret text (encrypted with the app key), last_four, timestamps | unique (user_id, provider); provider in anthropic, openai, google; user_id cascades | AGT-04, 29 |
| ai_chats | id, user_id, title, provider, model, model_name, timestamps | title 1 to 80; user_id cascades | AGT-23, 25 |
| ai_turns | id, chat_id, user_id, idempotency_key uuid, message, context text, status, activity, parts jsonb, messages jsonb, notice_code, provider, model, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens bigint, stop_requested bool, beat_at, created_at, finished_at | unique (user_id, idempotency_key); **unique (user_id) where status = running**; message 1 to 4000 characters; finished_at set exactly when not running; chat_id cascades | AGT-18 to 22 |
| ai_changes | id, user_id, turn_id, position, action, item_kind, item_id, title, detail, before jsonb, after jsonb, state, answered_at, timestamps | action, item_kind, state in their names; asked and kept only for delete; unique (turn_id, position); turn_id cascades | AGT-01, 02, 10 to 15 |
| users (added) | ai_provider, ai_model, ai_model_name | all set or all null | AGT-25 |

Indexes: ai_chats (user_id, updated_at desc); ai_turns (chat_id, created_at).

## Tools the model sees
Dates are `YYYY-MM-DD`, times `HH:MM`, both on the person's clock; the server turns them into what the tables store. An invalid value comes back to the model as a refused call with the reason the person would have read.

| Tool | Arguments |
|---|---|
| get_schedule | from, to (at most 31 days): tasks and events with ids, done or not |
| find_tasks | words?, state: open \| done \| overdue \| no_date; at most 50 |
| suggest_times | only in a drafted week, see memory.md |
| add_task | title, date?, start?, minutes?, tag? |
| edit_task | id, title?, date?, start?, minutes?, tag?, done?, clear?: list of date, start, tag |
| add_event | title, date, start, end_date?, end |
| edit_event | id, title?, date?, start?, end_date?, end? |
| ask_to_delete | items: list of { kind, id }, at most 50 |

## Decisions
- **The runner is separate from the request.** POST stores the turn and spawns the work, so closing the page neither loses the answer nor cuts a change in half (AGT-19). The framework ties a run to its HTTP stream; we consume that stream inside our own task instead. Rejected: a queue job, which would make every self-host run a second process before the first answer.
- **The browser is always sent the whole turn, never a piece.** At most ten times a second, from a watch channel that keeps only the newest value. A lost connection or a reload needs no catching up, and one code path serves both. When the runner lives in another process, the endpoint reads the row once a second instead.
- **Checkpoints:** the row is written after every step and at least once a second while text arrives, with `beat_at`. A running turn whose `beat_at` is older than 60 seconds is closed as failed, `interrupted`, by whoever looks at it next, so a crash cannot block a person (AGT-20).
- **One running turn per person is a unique index,** not a check in code.
- **Deleting never happens in the model's loop.** `ask_to_delete` stores questions (`asked`) and tells the model that the person decides. The person's own press deletes, through the planner. No wording in a title or a chat can reach that code (AGT-02, 08). Rejected: the framework's paused tool calls, which hold the whole chat until answered.
- **Tools that write run one at a time.** The framework runs the calls of one step together; two of ours would lock the person and the turn in opposite order, and one could build on a stale read of the same item.
- **Undo compares fields, not timestamps.** `before` and `after` hold only the fields the change touched, where the day, start and length of a task count as one, and so do the start and end of an event. `before` also keeps `done_at` when a done task was reopened. Undo applies `before` only if those fields still equal `after`; otherwise it answers changed_since (AGT-11, 12), also when a field that depends on them changed or the planner would refuse the old values. Undoing an add needs every field unchanged. All of it in one transaction that locks the item. Both hold the model's field names (`due_on`, `starts_at`); for a delete, `before` is the whole item and `after` is null.
- **We store the messages, not the framework.** Its conversation tables have no owner and no constraints. `messages` holds the framework's own message values of finished steps; earlier turns are replayed in full, **without their reasoning parts**. Newer models refuse a chat whose reasoning was trimmed or edited, and reasoning from one provider means nothing to another; leaving all of it out for earlier turns avoids both. Within a turn nothing is touched. Nothing is ever dropped from the front of a chat: a chat that no longer fits says so (`too_long`).
- **`context` goes with the message, never into the instructions:** the date, time and zone, and what the person did since the last turn (deleted, kept, undid). It is stored, so replays are identical and the provider's cache keeps working.
- **Keys and models come from the provider.** Saving a key asks the provider for its models: a refusal means a bad key (AGT-28). The list is cached for an hour per person and provider. Models that cannot chat with tools are left out by what the provider reports or by name; typing a name is always possible (AGT-26).
- **A first key chooses a default model** when there is none: the first of our short preferred list the key can use, else the newest. Removing the key of the default model moves to another connected provider the same way, or to none.
- **Token counts are stored per turn, prices are not.** Prices belong to the billing milestone.
- **A stopped turn keeps finished steps.** The tokens of the step that was cut are unknown to us; the framework loses them.
- Output limit 16,000 tokens a step, 25 steps, 10 minutes a turn, 120 seconds of silence from the provider.
