// The run routes of docs/architecture/runs.md. Every reply is checked before the rest of the page sees it.

import { GENERIC, GONE, OFFLINE, UNREADABLE, isRecord, isString, mayBeStored, send } from '@/lib/http';
import type { Failure, Outcome } from '@/lib/http';
import type {
    ListedReport,
    Power,
    ReasonCode,
    Repeats,
    Reported,
    Routine,
    Run,
    RunDetail,
    RunPlan,
    RunState,
} from '@/types';

export { GONE, OFFLINE, UNREADABLE, mayBeStored };
export type { Failure, Outcome };

/** Every power, in the order a picker shows them. `Power` in types.ts is derived from this list. */
export const POWERS = ['claude', 'openai', 'claude_app', 'own_app'] as const;
export const REPEATS = ['never', 'daily', 'weekdays', 'weekly'] as const;
export const RUN_STATES = [
    'planned',
    'starting',
    'offered',
    'running',
    'waiting',
    'handed_over',
    'done',
    'failed',
    'stopped',
] as const;
export const REASON_CODES = [
    'missed',
    'overlap',
    'no_key',
    'no_routine',
    'routine_refused',
    'not_picked_up',
    'app_failed',
    'key_refused',
    'no_credit',
    'rate_limited',
    'unavailable',
    'provider_trouble',
    'declined',
    'model_gone',
    'budget',
    'time_limit',
    'unknown_start',
    'ended_early',
    'stop_unconfirmed',
    'other',
] as const;

export const isPower = (value: unknown): value is Power => POWERS.some((power) => power === value);
export const isRepeats = (value: unknown): value is Repeats => REPEATS.some((repeats) => repeats === value);
const isState = (value: unknown): value is RunState => RUN_STATES.some((state) => state === value);
const isReasonCode = (value: unknown): value is ReasonCode => REASON_CODES.some((code) => code === value);

/** A date the browser can read; one it cannot would break whatever formats it. */
const isDate = (value: unknown): value is string => isString(value) && !Number.isNaN(Date.parse(value));
const isNullable = <T>(value: unknown, holds: (each: unknown) => each is T): value is T | null =>
    value === null || holds(value);
const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);

export function isRun(value: unknown): value is Run {
    if (!isRecord(value)) return false;
    const { reason } = value;
    return (
        isNullable(value.id, isString) &&
        isString(value.planId) &&
        isNullable(value.slotOn, isString) &&
        isDate(value.startsAt) &&
        isString(value.title) &&
        isPower(value.power) &&
        isState(value.state) &&
        typeof value.stopping === 'boolean' &&
        (reason === null || (isRecord(reason) && isReasonCode(reason.code) && isString(reason.message)))
    );
}

/** A schedule an app reported, as Settings lists it: it may have no next time. */
export function isListedReport(value: unknown): value is ListedReport {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.app) &&
        isString(value.name) &&
        isString(value.runsWhen) &&
        isNullable(value.nextAt, isDate) &&
        isDate(value.seenAt)
    );
}

/** The calendar's: only schedules with a next time have a place on it. */
export const isReported = (value: unknown): value is Reported => isListedReport(value) && value.nextAt !== null;

export function isRunDetail(value: unknown): value is RunDetail {
    const fields = isRecord(value) ? value : {};
    return (
        isRun(value) &&
        isString(fields.instructions) &&
        isNullable(fields.model, isString) &&
        isNullable(fields.result, isString) &&
        isNullable(fields.url, isString) &&
        isNullable(fields.stopRequestedAt, isDate) &&
        isNullable(fields.startedAt, isDate) &&
        isNullable(fields.finishedAt, isDate) &&
        isNullable(fields.costCents, isNumber) &&
        isNullable(fields.spendLimitCents, isNumber) &&
        typeof fields.appGone === 'boolean'
    );
}

export function isRunPlan(value: unknown): value is RunPlan {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.title) &&
        isString(value.instructions) &&
        isPower(value.power) &&
        isNullable(value.model, isString) &&
        isNullable(value.routineId, isString) &&
        isNullable(value.spendLimitCents, isNumber) &&
        isString(value.firstOn) &&
        isNumber(value.startMinute) &&
        isRepeats(value.repeats) &&
        isNullable(value.nextAt, isDate)
    );
}

export function isRoutine(value: unknown): value is Routine {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.name) &&
        isString(value.routineId) &&
        isString(value.lastFour)
    );
}

const unexpected: Failure = { ok: false, message: GENERIC, code: UNREADABLE };

/** The reply's body when it is an object that `holds` approves, else a failure. */
async function checked<T>(
    sending: Promise<Outcome<unknown>>,
    holds: (body: Record<string, unknown>) => T | null,
): Promise<Outcome<T>> {
    const result = await sending;
    if (!result.ok) return result;
    const value = isRecord(result.value) ? holds(result.value) : null;
    return value === null ? unexpected : { ok: true, value };
}

/** The plan a 409 of POST /run-plans carries: the one that key already made, which the typed values then edit. */
export function storedPlan(refused: Failure): RunPlan | null {
    const body = refused.status === 409 && isRecord(refused.body) ? refused.body : null;
    return body !== null && isRunPlan(body.plan) ? body.plan : null;
}

const oneRun = (body: Record<string, unknown>) => (isRunDetail(body.run) ? body.run : null);
const onePlan = (body: Record<string, unknown>) => (isRunPlan(body.plan) ? body.plan : null);

/** The body of POST /run-plans; the fields a power does not use are left out. */
export type NewPlan = {
    key: string;
    title: string;
    instructions: string;
    power: Power;
    model?: string;
    routineId?: string;
    spendLimitCents?: number;
    firstOn: string;
    startMinute: number;
    repeats: Repeats;
};
/** The fields of a plan that changed; `null` clears one that may be empty. */
export type PlanChanges = Partial<Omit<NewPlan, 'key' | 'model' | 'routineId' | 'spendLimitCents'>> & {
    model?: string | null;
    routineId?: string | null;
    spendLimitCents?: number | null;
};
export type NewRoutine = { name: string; routineId: string; token: string };

/** The answer to GET /runs: the runs, and beside them what the person's apps reported for the same days. */
export type Listed = Outcome<Run[]> & { reported?: Reported[] };

export type RunsApi = {
    listRuns: (from: string, to: string) => Promise<Listed>;
    openRun: (id: string) => Promise<Outcome<RunDetail>>;
    stopRun: (id: string) => Promise<Outcome<RunDetail>>;
    againRun: (id: string, key: string) => Promise<Outcome<RunDetail>>;
    createPlan: (plan: NewPlan) => Promise<Outcome<RunPlan>>;
    openPlan: (id: string) => Promise<Outcome<RunPlan>>;
    /** The plan that a save with this key made, cancelled or not; the code is GONE when it made none. */
    planOfKey: (key: string) => Promise<Outcome<RunPlan>>;
    editPlan: (id: string, changes: PlanChanges) => Promise<Outcome<RunPlan>>;
    cancelPlan: (id: string) => Promise<Outcome>;
    restorePlan: (id: string) => Promise<Outcome<RunPlan>>;
    cancelDay: (id: string, date: string) => Promise<Outcome>;
    restoreDay: (id: string, date: string) => Promise<Outcome<RunPlan>>;
    startPlan: (id: string, key: string) => Promise<Outcome<RunDetail>>;
    saveRoutine: (routine: NewRoutine) => Promise<Outcome<Routine>>;
    removeRoutine: (id: string) => Promise<Outcome>;
};

async function done(sending: Promise<Outcome<unknown>>): Promise<Outcome> {
    const result = await sending;
    return result.ok ? { ok: true, value: undefined } : result;
}

export const runsApi: RunsApi = {
    listRuns: async (from, to) => {
        const result = await checked(send('GET', `/runs?from=${from}&to=${to}`), ({ runs, reported }) =>
            Array.isArray(runs) && runs.every(isRun) && Array.isArray(reported) && reported.every(isReported)
                ? { runs, reported }
                : null,
        );
        return result.ok ? { ok: true, value: result.value.runs, reported: result.value.reported } : result;
    },
    openRun: (id) => checked(send('GET', `/runs/${id}`), oneRun),
    stopRun: (id) => checked(send('POST', `/runs/${id}/stop`), oneRun),
    againRun: (id, key) => checked(send('POST', `/runs/${id}/again`, { key }), oneRun),
    createPlan: (plan) => checked(send('POST', '/run-plans', plan), onePlan),
    openPlan: (id) => checked(send('GET', `/run-plans/${id}`), onePlan),
    planOfKey: (key) => checked(send('GET', `/run-plans/${key}?by=key`), onePlan),
    editPlan: (id, changes) => checked(send('PATCH', `/run-plans/${id}`, changes), onePlan),
    cancelPlan: (id) => done(send('DELETE', `/run-plans/${id}`)),
    restorePlan: (id) => checked(send('POST', `/run-plans/${id}/restore`), onePlan),
    cancelDay: (id, date) => done(send('DELETE', `/run-plans/${id}/days/${date}`)),
    restoreDay: (id, date) => checked(send('POST', `/run-plans/${id}/days/${date}/restore`), onePlan),
    startPlan: (id, key) => checked(send('POST', `/run-plans/${id}/start`, { key }), oneRun),
    saveRoutine: (routine) =>
        checked(send('POST', '/settings/runs/routines', routine), (body) =>
            isRoutine(body.routine) ? body.routine : null,
        ),
    removeRoutine: (id) => done(send('DELETE', `/settings/runs/routines/${id}`)),
};
