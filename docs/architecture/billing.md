Rev: 10 | Updated: 2026-12-27

# Plans, billing and credits: contract, data and design

Serves rules/plans-and-billing.md. Platform only: in self-host every address here answers 404 and nothing below runs. Facts about Stripe were read on 2026-12-27 from its OpenAPI file and SDKs, API version `2026-12-16.endive`; nothing was tried on a real account.

## Shape
```
Upgrade / Buy ─► POST /billing/... ─► Stripe Checkout page ─► back to /settings/plan
Stripe ─► POST /stripe/webhook ─► signature ─► event kept once ─► read the object fresh from Stripe ─► wallet
AI step, learning, run ─► billing::charge(source, cost) ─► allowance first, then credits
```
| Module | Owns |
|---|---|
| `src/billing/stripe.rs` | the calls to Stripe and the webhook signature; the only file that knows Stripe's shapes |
| `src/billing/sync.rs` | what an event means for a person: subscription, allowance, credits |
| `src/billing/wallet.rs` | what is left, charge, hold, release. The only code that changes money |
| `src/billing/prices.rs` | list prices per model and the cost of a step. Pure |
| `src/models/user.rs` | `can(Feature)`: the one question for what a plan allows |

## Configuration
`STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET`, `STRIPE_PRO_PRICE` (a monthly 30 dollar price); read only on the platform. All or none: some but not all refuses to start. With none, everyone is on Basic and upgrading says that payment is not open yet. `FACEDIVE_STRIPE_STAND_IN_URL` only with `APP_ENV=local`. The platform's AI keys are `FACEDIVE_ANTHROPIC_KEY`, `FACEDIVE_OPENAI_KEY` and `FACEDIVE_GOOGLE_KEY`.

## Data
Money is whole micro-dollars (1 dollar = 1,000,000), bigint.
| Table | Fields | Constraints | Serves |
|---|---|---|---|
| wallets | user_id, stripe_customer_id null, credit_micros, open_checkout_id null, updated_at | primary key user_id; unique customer | PLN-16, 18 |
| subscriptions | id, user_id, stripe_id, status, period_start, period_end, cancel_at_period_end, synced_at | unique stripe_id; unique (user_id) where the status is active, past_due or trialing | PLN-02, 06, 09 |
| allowances | id, user_id, period_start, period_end, granted_micros, used_micros, invoice_id, ended_at null | unique (user_id, period_start), unique invoice_id; 0 <= used <= granted | PLN-03, 08, 10 |
| credit_entries | id, user_id, kind, micros, source, created_at | append-only; kind in purchase, refund, dispute, returned, use; refund and dispute lower the balance, returned undoes one of them; unique (kind, source) | PLN-16 to 19 |
| usage_entries | id, user_id, kind, source, model, micros, from_allowance, from_credits, estimated bool, created_at | append-only; kind in turn, learning, run; unique (kind, source); from_allowance + from_credits <= micros | PLN-11 to 13 |
| run_holds | run_id, user_id, micros, credits_only bool | primary key run_id | PLN-14 |
| stripe_events | id, type, created_at | primary key is Stripe's event id | PLN-19 |
| unpaid_requests | id, user_id, turn_id null, step null, model, micros, created_at | unique (turn_id, step); both or neither set | PLN-11, 13: what was sent on Facedive's keys and is not charged yet, so that a crash loses no charge; `turn_id` is no foreign key, so deleting a chat keeps the charge |

`users.plan` stays the stored answer to "Pro or Basic"; only `sync.rs` writes it.

## Types and routes
```ts
type PlanInfo = { plan: 'basic' | 'pro'; paymentsOpen: boolean; renewsAt: string | null; endsAt: string | null; paymentFailed: boolean; hasCustomer: boolean
                  allowance: { usedMicros: number; grantedMicros: number } | null; creditMicros: number; heldMicros: number
                  purchases: { id: string; micros: number; refundedMicros: number; boughtAt: string }[] }
type Money = { state: 'ok' | 'low' | 'paused'; leftMicros: number } | null   // shared prop `money`, null in self-host and on Basic
```
| Method and path | Body | Success | Failure |
|---|---|---|---|
| GET /settings/plan | | page Settings, section plan, props planSettings: PlanInfo | 404 in self-host |
| POST /billing/upgrade | { key: uuid } | 200 { url } | 409 { code: "already_pro" or "other_subscription" }; 503 { code: "payments_closed" } |
| POST /billing/credits | { key: uuid, dollars: 10, 20 or 50 } | 200 { url } | 403 pro_only; 503 |
| POST /billing/portal | | 200 { url } | 404 without a customer |
| POST /billing/refresh | | 200 { plan: PlanInfo }: asks Stripe itself, for a page that is back before the webhook | |
| POST /stripe/webhook | raw body | 200 | 400 on a bad signature; 500 makes Stripe send it again |

Stripe sends people back to `/settings/plan?payment=done` after paying and `/settings/plan?payment=cancelled` after turning back; the portal returns to `/settings/plan`. The page then asks `POST /billing/refresh`.

A route that needs Pro answers 403 `{ code: "pro_only", message }` to a Basic person; a turn or run without money 402 `{ code: "no_money", message }`.

## Decisions
- **An event is only a hint; the truth is read fresh from Stripe.** Events arrive late, twice and out of order. The handler checks the signature (HMAC-SHA256 over `{t}.{raw body}`, any `v1`, 300 seconds), then fetches the subscription, invoice, session or charge and stores that. The event id and its effects are written in one transaction.
- **The allowance is granted by a paid invoice**, for the period on its subscription line, keyed by the invoice. So a failed renewal gives nothing (PLN-08), and a repeat changes nothing (PLN-19).
- **Every change of money locks the person's wallet row first**, then writes its entry. The unique source makes a repeat harmless: a turn step is `{turn_id}:{step}`, a run its id, a purchase its payment intent.
- **Cost is worked out per step**, because some prices depend on the length of the prompt, from tokens the provider reports. The table of prices is in code with its date and source. Claude's are official. OpenAI's own page could not be opened from here; those come from a public list and **must be checked before the platform opens**. Google models have no price here, so the platform does not offer them.
- **A step cut off by Stop, an error or the time limit** never reports its tokens. It is charged as an estimate: the prompt of the step before plus the text since, and what was streamed, 4 characters a token, marked `estimated`. Rejected: charging nothing, which makes pressing Stop a way to use the AI for free.
- **Before each step the wallet is asked**; at zero the turn ends with notice `no_money`. The allowance takes what fits, then credits; what is above both is recorded and not charged (PLN-13).
- **A run holds its spending limit** from its claim to its end; `left = allowance + credits - holds`. A run whose cost never becomes known is charged its whole limit, because it may have been spent.
- **A run that spans a renewal is charged to the month in which it ends.**
- **One subscription:** upgrading expires the person's earlier open Checkout first. Should two still be paid, the later one is cancelled at Stripe, its payment refunded, and an error is reported. The refund is marked as ours; if it fails later it is owed again. One made by hand in Stripe is not. Upgrading asks Stripe first and is refused while the customer has any subscription, at any price, that is not over.
- **`User::can(Feature)`** replaces `agent_on()` for people: self-host allows everything, the platform asks for Pro. A Basic person sees the place of the feature with one sentence, not a 404.
- **Losing Pro ends no connection**; `/mcp` answers with an error that says Pro is needed, so coming back needs no new sign-in.
- **No card, address or tax number is stored**, only Stripe's ids.
- **Refunds and disputes are matched to a total, not added up.** Each event reads all refunds and disputes of its payment from Stripe again, so order and repeats do not matter. The ledger source is `{payment}:{refund or dispute}:{number}` (PLN-18, 19).
- **Missed news:** the tick `billing-news` asks Stripe once a day, and at start, for the last 7 days of the events the webhook handles, and puts each through the same code. After Stripe could not be reached, for the list or for one event, it asks again within the hour; owed refunds are still tried once a day.

## Where the plan is asked
`Feature` is one of agent, runs, memory, apps. On the platform:

| Place | Basic | Pro |
|---|---|---|
| shared prop `agent` | null | as in self-host; `ready` means Facedive has a key |
| shared props `runs`, `connections` | sent as they are, so that old runs, routines and connections stay visible | as in self-host |
| starting, changing or repeating work of the AI, a run, a draft or learning | 403 `pro_only` | allowed; 402 `no_money` when nothing is left, except planning a run for later, which only warns (PLN-25) |
| reading old chats, memories, runs; deleting them; stopping a run; removing a routine or connection | allowed | allowed |
| undoing or keeping a change to one's own tasks | allowed, except bringing back a run | allowed |
| connecting an app, a new routine | 403 `pro_only` | allowed |
| `/mcp` | an error that says Pro is needed; the connection stays | allowed |
| Pro ends in the middle of a turn | the turn stops with notice `needs_pro` and keeps what was done | |
| a run planned for a day without Pro | failed, notice `needs_pro` | runs |
| entering an AI key | 404 for everyone | 404 for everyone |

- **Facedive's own keys** come from `FACEDIVE_ANTHROPIC_KEY`, `FACEDIVE_OPENAI_KEY` and `FACEDIVE_GOOGLE_KEY`, read on the platform only and never written to a log or a page. A provider without a key, and a model without a known price, are not offered (PLN-11, 15).
- **The plan is asked again when work starts**, not only when it is planned: at the claim of a run, at the start of a turn and before each learning request.

## After the review
- **Renewal:** the past allowance stays usable until the new month's bill is paid or a try fails, 24 hours at most (PLN-24).
- **Only `STRIPE_PRO_PRICE` gives Pro.** To change the price later, first move the running subscriptions to the new one in Stripe; otherwise everyone at the old price becomes Basic and cannot upgrade until that subscription is ended in Manage payment.
- **Money back takes the same share of the credits** as was refunded of the total paid, tax included. A dispute in another currency counts by the payment's own amount.
- **`owed_refunds`** keeps a refund of a second subscription that Stripe refused, or that failed later; it is tried again daily and blocks nobody. **`payment_checks`** keeps when a payment was last asked about, so that an older answer never wins and no call to Stripe is made under the wallet's lock.
- Files: `billing/checkout.rs` opens the pages, `billing/refusal.rs` holds the refusals, `billing/stripe/{mod,shapes,webhook}.rs` talks to Stripe.
- Limit: up to 100 subscriptions of one customer are read.
