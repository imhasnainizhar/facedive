import type { PROVIDERS } from '@/features/agent/api';
import type { POWERS, REASON_CODES, REPEATS, RUN_STATES } from '@/features/runs/api';

// The contract's types (docs/architecture/interface-contract.md), word for word. Mirrored by src/http/payloads.rs.
export type Tag = 'work' | 'personal' | 'admin' | 'health';
export type Task = {
    id: string;
    title: string;
    status: 'todo' | 'done';
    dueOn: string | null;
    startMinute: number | null;
    durationMinutes: number | null;
    tag: Tag | null;
    doneAt: string | null;
};
export type Event = { id: string; title: string; startsAt: string; endsAt: string; source: 'own' | 'google' };
export type Limit = { used: number; max: number };
export type Accent = 'blue' | 'red' | 'orange' | 'green' | 'purple' | 'pink';

// Shared props on every page.
export type Mode = 'platform' | 'self-host';
export type Plan = 'basic' | 'pro';
export type User = {
    id: string;
    name: string;
    email: string;
    timezone: string;
    accent: Accent;
    plan: Plan | null; // null in self-host
};
export type Flash = { status: string | null };
/** Null on the platform: nothing about the agent is shown there. `ready` means at least one key or the local server. */
export type AgentState = { ready: boolean; model: Model | null };
/** Null on the platform: runs are not shown there. A power is `ready` once its key or a routine is saved. */
export type RunsState = { powers: { id: Power; ready: boolean }[]; routines: { id: string; name: string }[] };
/** What is left for AI. Null in self-host and on Basic. `low` from 80 percent of the allowance; `paused` at nothing left. */
export type Money = { state: 'ok' | 'low' | 'paused'; leftMicros: number } | null;
export type SharedProps = {
    mode: Mode;
    user: User | null;
    agent: AgentState | null;
    runs: RunsState | null;
    money: Money;
    flash: Flash;
};

// Props of the pages that take some beside the shared ones.
export type RegisterProps = { signupOpen: boolean };
export type CalendarProps = {
    /** Differs on every full load, and is absent from a visit that asks for `weekStart` alone. */
    loadedAt: string;
    weekStart: string;
    today: string;
    tasks: Task[];
    events: Event[];
    listTasks: Task[];
    moreDone: string | null;
    limit: Limit | null;
};

// The AI agent (docs/architecture/agent.md), word for word. Mirrored by src/http/payloads/agent.rs.
export type Provider = (typeof PROVIDERS)[number];
export type Model = { provider: Provider; id: string; name: string };
export type Chat = { id: string; title: string; model: Model; updatedAt: string };
export type NoticeCode =
    | 'key_refused'
    | 'no_credit'
    | 'rate_limited'
    | 'unavailable'
    | 'declined'
    | 'too_long'
    | 'model_gone'
    | 'no_key'
    | 'no_money'
    | 'step_limit'
    | 'length_limit'
    | 'interrupted'
    | 'other';
export type Change = {
    id: string;
    action: 'add' | 'edit' | 'delete';
    itemKind: 'task' | 'event';
    itemId: string;
    title: string;
    detail: string;
    state: 'asked' | 'applied' | 'undone' | 'kept';
    undoable: boolean;
    /** The item as it is now; null when it is deleted. */
    item: Task | Event | null;
};
export type Part = { kind: 'text'; text: string } | { kind: 'change'; change: Change };
export type Turn = {
    id: string;
    chatId: string;
    message: string;
    status: 'running' | 'done' | 'stopped' | 'failed';
    activity: string | null;
    parts: Part[];
    notice: { code: NoticeCode; message: string } | null;
    createdAt: string;
};
export type ProviderState = { id: Provider; connected: boolean; lastFour: string | null };

// Agent runs (docs/architecture/runs.md), word for word. Mirrored by src/http/payloads/runs.rs.
export type Power = (typeof POWERS)[number];
export type Repeats = (typeof REPEATS)[number];
export type RunState = (typeof RUN_STATES)[number];
export type ReasonCode = (typeof REASON_CODES)[number];
/** `id` is null only for a coming slot. A cancelled day is never sent. */
export type Run = {
    id: string | null;
    planId: string;
    slotOn: string | null;
    startsAt: string;
    title: string;
    power: Power;
    state: RunState;
    stopping: boolean;
    reason: { code: ReasonCode; message: string } | null;
};
export type RunDetail = Run & {
    instructions: string;
    model: string | null;
    result: string | null;
    url: string | null;
    startedAt: string | null;
    finishedAt: string | null;
    costCents: number | null;
    spendLimitCents: number | null;
};
export type RunPlan = {
    id: string;
    title: string;
    instructions: string;
    power: Power;
    model: string | null;
    routineId: string | null;
    spendLimitCents: number | null;
    firstOn: string;
    startMinute: number;
    repeats: Repeats;
    nextAt: string | null;
};
export type Routine = { id: string; name: string; routineId: string; lastFour: string };
export type RunSettingsProps = { routines: Routine[] };

// Plans and billing (docs/architecture/billing.md), word for word. Mirrored by src/http/payloads/billing.rs. Money is
// whole micro-dollars.
export type PlanInfo = {
    plan: Plan;
    paymentsOpen: boolean;
    renewsAt: string | null;
    endsAt: string | null;
    paymentFailed: boolean;
    allowance: { usedMicros: number; grantedMicros: number } | null;
    creditMicros: number;
    heldMicros: number;
    purchases: { id: string; micros: number; boughtAt: string }[];
};
export type PlanSettingsProps = { planSettings: PlanInfo };
