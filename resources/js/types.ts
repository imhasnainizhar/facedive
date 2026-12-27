import type { PROVIDERS } from '@/features/agent/api';
import type { MEMORY_KINDS, MEMORY_SOURCES } from '@/features/memory/api';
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
    files: TaskFile[];
};
export type Event = {
    id: string;
    title: string;
    startsAt: string;
    endsAt: string;
    source: 'own' | 'google';
    allDay: boolean;
    editable: boolean;
    /** Why it can only be changed in Google Calendar, when there is a word for it; null for an editable one. */
    readOnlyWhy: 'repeats' | 'guests' | 'not_yours' | 'birthday' | null;
    link: string | null;
};
export type Limit = { used: number; max: number };
export type Accent = 'blue' | 'red' | 'orange' | 'green' | 'purple' | 'pink';

// Shared props on every page: `mode`, `user`, `agent`, `runs`, `money`, `connections` and `flash`.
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
/**
 * Null when the plan has no agent. `ready` means at least one key or the local server, and on the platform a key of
 * Facedive; `learns` that the person lets Facedive learn about them.
 */
export type AgentState = { ready: boolean; model: Model | null; learns: boolean };
/**
 * Null only when signed out: Basic keeps its old runs and routines in sight. A power is `ready` once its key or a routine
 * is saved, or an app is connected; on the platform the key is Facedive's.
 */
export type RunsState = { powers: { id: Power; ready: boolean }[]; routines: { id: string; name: string }[] };
/** What is left for AI. Null in self-host and on Basic. `low` from 80 percent of the allowance; `paused` at nothing left. */
export type Money = { state: 'ok' | 'low' | 'paused'; leftMicros: number } | null;
/** Null only when signed out: Basic keeps its connections in sight. `waiting` counts the delete questions apps asked. */
export type ConnectionsState = { waiting: number };
export type SharedProps = {
    mode: Mode;
    user: User | null;
    agent: AgentState | null;
    runs: RunsState | null;
    money: Money;
    connections: ConnectionsState | null;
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
    | 'needs_pro'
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
export type Part =
    | { kind: 'text'; text: string }
    | { kind: 'change'; change: Change }
    | { kind: 'memory'; memory: Remembered };
export type Turn = {
    id: string;
    chatId: string;
    message: string;
    status: 'running' | 'done' | 'stopped' | 'failed';
    activity: string | null;
    parts: Part[];
    notice: { code: NoticeCode; message: string } | null;
    draftWeek: string | null;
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
    stopRequestedAt: string | null;
    startedAt: string | null;
    finishedAt: string | null;
    costCents: number | null;
    spendLimitCents: number | null;
    /** The app that took the run is disconnected, so no result can come. */
    appGone: boolean;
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
/** A schedule as an app reported it (BR-RUN-08): shown, never run or changed here. */
export type Reported = { id: string; app: string; name: string; runsWhen: string; nextAt: string; seenAt: string };
/** As Settings lists every reported schedule, one without a next time included. */
export type ListedReport = Omit<Reported, 'nextAt'> & { nextAt: string | null };
export type RunSettingsProps = { routines: Routine[] };

export type TaskFile = { id: string; name: string; mime: string; link: string };
export type Integrations = {
    google: {
        ready: boolean;
        email: string | null;
        trouble: boolean;
        unavailable: boolean;
        syncedAt: string | null;
    };
    drive: { ready: boolean; pickerKey: string; projectNumber: string; clientId: string } | null;
    slack: { ready: boolean; team: string | null; trouble: boolean; planMinute: number | null };
};

// Plans and billing (docs/architecture/billing.md), word for word. Mirrored by src/http/payloads/billing.rs. Money is
// whole micro-dollars.
export type PlanInfo = {
    plan: Plan;
    paymentsOpen: boolean;
    renewsAt: string | null;
    endsAt: string | null;
    paymentFailed: boolean;
    hasCustomer: boolean;
    allowance: { usedMicros: number; grantedMicros: number } | null;
    creditMicros: number;
    heldMicros: number;
    leftMicros: number;
    /** `refundedMicros`: the part of the pack taken back by a refund or a dispute. */
    purchases: { id: string; micros: number; boughtAt: string; refundedMicros: number }[];
};
export type PlanSettingsProps = { planSettings: PlanInfo };
// Memory and the drafted week (docs/architecture/memory.md), word for word. Mirrored by src/http/payloads/memory.rs.
export type MemoryKind = (typeof MEMORY_KINDS)[number];
export type MemorySource = (typeof MEMORY_SOURCES)[number];
export type Memory = {
    id: string;
    kind: MemoryKind;
    text: string;
    happenedOn: string | null;
    source: MemorySource;
    updatedAt: string;
};
export type Habit = { text: string; basis: string };
/** The "Remembered" line of a turn. */
export type Remembered = { id: string; text: string; forgotten: boolean };
export type MemorySettingsProps = {
    memories: Memory[];
    habits: Habit[];
    learns: boolean;
    uses: boolean;
    /** Whether hours online are kept, also ones that make no habit yet. */
    online: boolean;
};
export type Suggestion = {
    id: string;
    taskId: string | null;
    title: string;
    dueOn: string;
    startMinute: number;
    durationMinutes: number;
    tag: Tag | null;
    why: string;
};

// Connected apps (docs/architecture/connector.md), word for word. Mirrored by src/http/payloads/connect.rs.
/** `host` is the site the app's answers go to. */
export type Connection = {
    id: string;
    name: string;
    host: string;
    connectedAt: string;
    lastUsedAt: string | null;
    /** The runs this app has taken and not finished. */
    workUnderWay: number;
};
/** A change an app made or a delete it asked about: a `Change` with the app's name and when it happened. */
export type AppChange = Change & { app: string; at: string };
export type AppSettingsProps = {
    address: string;
    connections: Connection[];
    asked: AppChange[];
    changes: AppChange[];
    more: string | null;
    reported: ListedReport[];
};
