// What the run form edits, how it is checked, and what it becomes when sent. Pure, so it can be tested without a page.

import { parseDate, FIRST_YEAR, LAST_YEAR } from '../calendar/dates';
import { newKey } from '../calendar/form';
import { instantAt } from '../calendar/zone';
import { GONE, storedPlan } from './api';
import type { Failure, NewPlan, Outcome, PlanChanges, RunsApi } from './api';
import { sameSession } from './session';
import { isReady } from './state';
import type { Power, Provider, Repeats, RunPlan, RunsState } from '@/types';

export const TITLE_MAX = 200;
export const INSTRUCTIONS_MAX = 10_000;
/** From this many characters the instructions field shows the count. */
export const COUNTER_FROM = 9000;
export const DEFAULT_LIMIT_CENTS = 200;
export const MIN_LIMIT_CENTS = 10;
export const MAX_LIMIT_CENTS = 5000;

/** The provider whose models a power can use; a routine and the person's own app have none. */
export const PROVIDER_OF: Record<Power, Provider | null> = {
    claude: 'anthropic',
    openai: 'openai',
    claude_app: null,
    own_app: null,
};

export const REPEAT_LABEL: Record<Repeats, string> = {
    never: 'Does not repeat',
    daily: 'Every day',
    weekdays: 'Every weekday',
    weekly: 'Every week on this day',
};

export type RunValues = {
    title: string;
    instructions: string;
    power: Power;
    /** The model id; "" until chosen. Unused by the Claude app. */
    model: string;
    /** The routine's id; "" until chosen. Used only by the Claude app. */
    routineId: string;
    /** What the person typed, in dollars. */
    spendDollars: string;
    date: string;
    startMinute: number;
    repeats: Repeats;
};

export type RunErrors = Partial<
    Record<'title' | 'instructions' | 'power' | 'model' | 'routineId' | 'spend' | 'date' | 'time', string>
>;

/** The power that is chosen: one that is ready, or the one the plan being edited already has; else none. */
export function chosenPower(power: Power, runs: RunsState | null, target: Target): Power | null {
    return isReady(runs, power) || (target.mode === 'edit' && target.plan.power === power) ? power : null;
}

export function emptyValues(seed: { date: string; minute: number }, power: Power): RunValues {
    return {
        title: '',
        instructions: '',
        power,
        model: '',
        routineId: '',
        spendDollars: dollars(DEFAULT_LIMIT_CENTS),
        date: seed.date,
        startMinute: seed.minute,
        repeats: 'never',
    };
}

export function valuesOfPlan(plan: RunPlan): RunValues {
    return {
        title: plan.title,
        instructions: plan.instructions,
        power: plan.power,
        model: plan.model ?? '',
        routineId: plan.routineId ?? '',
        spendDollars: dollars(plan.spendLimitCents ?? DEFAULT_LIMIT_CENTS),
        date: plan.firstOn,
        startMinute: plan.startMinute,
        repeats: plan.repeats,
    };
}

/** 250 -> "2.50" */
export function dollars(cents: number): string {
    return (cents / 100).toFixed(2);
}

/** "2.5" -> 250; null when it is not a sum of dollars and cents. */
export function centsOf(text: string): number | null {
    const match = /^\$?(\d{1,3})(?:\.(\d{1,2}))?$/.exec(text.trim());
    if (match === null) return null;
    return Number(match[1]) * 100 + Number((match[2] ?? '').padEnd(2, '0'));
}

/** Characters as the server counts them: an emoji is one. */
export function lengthOf(text: string): number {
    return Array.from(text.trim()).length;
}

const money = (cents: number): string => (cents % 100 === 0 ? `$${cents / 100}` : `$${dollars(cents)}`);

function limitError(text: string): string | null {
    const cents = centsOf(text);
    if (cents === null || cents < MIN_LIMIT_CENTS || cents > MAX_LIMIT_CENTS) {
        return `Enter an amount from ${money(MIN_LIMIT_CENTS)} to ${money(MAX_LIMIT_CENTS)}.`;
    }
    return null;
}

/** What has to be right before sending, in the sentences the form shows. */
export function runErrors(values: RunValues, { checkTime, now, timeZone }: TimeCheck): RunErrors {
    const errors: RunErrors = {};
    const title = lengthOf(values.title);
    if (title === 0) errors.title = 'Give it a title.';
    else if (title > TITLE_MAX) errors.title = `Keep the title under ${TITLE_MAX + 1} characters.`;
    const words = lengthOf(values.instructions);
    if (words === 0) errors.instructions = 'Say what it should do.';
    else if (words > INSTRUCTIONS_MAX)
        errors.instructions = `Keep the instructions under ${INSTRUCTIONS_MAX + 1} characters.`;
    if (values.power === 'claude_app') {
        if (values.routineId === '') errors.routineId = 'Choose a routine.';
    } else if (values.power !== 'own_app') {
        if (values.model.trim() === '') errors.model = 'Choose a model.';
        const limit = limitError(values.spendDollars);
        if (limit !== null) errors.spend = limit;
    }
    const civil = parseDate(values.date);
    if (civil === null) errors.date = 'Pick a real date.';
    else if (civil.year < FIRST_YEAR || civil.year > LAST_YEAR)
        errors.date = `Pick a date from ${FIRST_YEAR} to ${LAST_YEAR}.`;
    else if (checkTime && instantAt({ date: values.date, minute: values.startMinute }, timeZone) <= now) {
        errors.time = 'Pick a time that has not passed.';
    }
    return errors;
}

export type TimeCheck = {
    /** Whether the start has to lie ahead: a new run, or an old one whose start was changed. */
    checkTime: boolean;
    now: number;
    timeZone: string;
};

export type Target = { mode: 'create' } | { mode: 'edit'; plan: RunPlan };

/** The start only counts when it is new: a repeating run that began last month keeps its first day. */
function startChanged(plan: RunPlan, values: RunValues): boolean {
    return values.date !== plan.firstOn || (values.startMinute !== plan.startMinute && values.repeats === 'never');
}

/** The body of a new plan; the fields a power does not use are left out. */
export function newPlanOf(key: string, values: RunValues): NewPlan {
    const base = {
        key,
        title: values.title.trim(),
        instructions: values.instructions.trim(),
        firstOn: values.date,
        startMinute: values.startMinute,
        repeats: values.repeats,
    };
    if (values.power === 'claude_app') return { ...base, power: values.power, routineId: values.routineId };
    if (values.power === 'own_app') return { ...base, power: values.power };
    return {
        ...base,
        power: values.power,
        model: values.model.trim(),
        spendLimitCents: centsOf(values.spendDollars) ?? DEFAULT_LIMIT_CENTS,
    };
}

/** Only what the person changed; what the new power does not use is cleared. */
export function changesOf(plan: RunPlan, values: RunValues): PlanChanges {
    const changes: PlanChanges = {};
    const title = values.title.trim();
    const instructions = values.instructions.trim();
    if (title !== plan.title) changes.title = title;
    if (instructions !== plan.instructions) changes.instructions = instructions;
    if (values.power !== plan.power) changes.power = values.power;
    if (PROVIDER_OF[values.power] === null) {
        if (values.power === 'claude_app') {
            if (values.routineId !== plan.routineId) changes.routineId = values.routineId;
        } else if (plan.routineId !== null) changes.routineId = null;
        if (plan.model !== null) changes.model = null;
        if (plan.spendLimitCents !== null) changes.spendLimitCents = null;
    } else {
        const model = values.model.trim();
        const cents = centsOf(values.spendDollars) ?? DEFAULT_LIMIT_CENTS;
        if (model !== plan.model) changes.model = model;
        if (cents !== plan.spendLimitCents) changes.spendLimitCents = cents;
        if (plan.routineId !== null) changes.routineId = null;
    }
    if (values.date !== plan.firstOn) changes.firstOn = values.date;
    if (values.startMinute !== plan.startMinute) changes.startMinute = values.startMinute;
    if (values.repeats !== plan.repeats) changes.repeats = values.repeats;
    return changes;
}

/**
 * One key for one action, kept until the action succeeds: a double click or a retry after a lost connection sends the
 * same key, so the server does it once (BR-RUN-14). `unsure` is true while the last try got no usable answer.
 */
export type ActionKey = {
    current: () => string;
    spent: () => void;
    unsure: () => boolean;
    answered: (unsure: boolean) => void;
};

export function actionKey(make: () => string = newKey): ActionKey {
    let key = make();
    let unsure = false;
    return {
        current: () => key,
        spent: () => {
            key = make();
            unsure = false;
        },
        unsure: () => unsure,
        answered: (lost) => {
            unsure = lost;
        },
    };
}

export type Saved =
    | { kind: 'invalid'; errors: RunErrors }
    | { kind: 'unchanged' }
    | { kind: 'sent'; outcome: Outcome<RunPlan> };

/**
 * A save whose answer was lost is sent again even when its time has passed meanwhile: the plan may exist and be
 * starting, and the server is the one that knows (`retry`).
 */
export async function savePlan(
    api: Pick<RunsApi, 'createPlan' | 'editPlan'>,
    target: Target,
    values: RunValues,
    key: string,
    {
        now,
        timeZone,
        retry = false,
        unchosen = false,
    }: { now: number; timeZone: string; retry?: boolean; unchosen?: boolean },
): Promise<Saved> {
    const checkTime = !retry && (target.mode === 'create' || startChanged(target.plan, values));
    const errors = runErrors(values, { checkTime, now, timeZone });
    if (unchosen) errors.power = 'Choose who does it.';
    if (Object.keys(errors).length > 0) return { kind: 'invalid', errors };
    if (target.mode === 'create') {
        const created = await api.createPlan(newPlanOf(key, values));
        return { kind: 'sent', outcome: created.ok ? created : await overStored(api, created, values) };
    }
    const changes = changesOf(target.plan, values);
    if (Object.keys(changes).length === 0) return { kind: 'unchanged' };
    return { kind: 'sent', outcome: await api.editPlan(target.plan.id, changes) };
}

/** The key was used for other content: what is typed now is saved over the plan that key made, once. */
async function overStored(
    api: Pick<RunsApi, 'editPlan'>,
    refused: Failure,
    values: RunValues,
): Promise<Outcome<RunPlan>> {
    const stored = storedPlan(refused);
    if (stored === null) return refused;
    const changes = changesOf(stored, values);
    return Object.keys(changes).length === 0 ? { ok: true, value: stored } : api.editPlan(stored.id, changes);
}

/** The server's sentences for the fields it refused, under the form's own field names. */
export function serverErrors(failure: Failure): RunErrors {
    const found = failure.errors ?? {};
    const errors: RunErrors = {};
    const names = {
        title: 'title',
        instructions: 'instructions',
        model: 'model',
        routineId: 'routineId',
        spendLimitCents: 'spend',
        firstOn: 'date',
        startMinute: 'time',
    } as const;
    for (const [field, name] of Object.entries(names)) {
        const message = found[field];
        if (message !== undefined) errors[name] = message;
    }
    return errors;
}

/** A form left unsent: reopened for the same target, it comes back with what was typed and the same key. */
export type KeptForm = { values: RunValues; key: ActionKey };

const kept = new Map<string, KeptForm>();

const keptKey = (target: Target): string => (target.mode === 'create' ? 'new' : target.plan.id);
/** Kept only for the session that typed it: `session` is what `sessionNow()` said when the save went out. */
export function keepForm(target: Target, form: KeptForm, session: number): void {
    if (sameSession(session)) kept.set(keptKey(target), form);
}
export const peekForm = (target: Target): KeptForm | undefined => kept.get(keptKey(target));
export const forgetForm = (target: Target): void => void kept.delete(keptKey(target));
export const forgetForms = (): void => kept.clear();

/**
 * What became of the save a kept new run was left with. When its key made a plan, that plan is the answer and the form is
 * forgotten: text typed over it would otherwise be saved over the plan. `null` when the form may come back as it was.
 */
export async function settleKept(api: Pick<RunsApi, 'planOfKey'>): Promise<Outcome<RunPlan | null>> {
    const target: Target = { mode: 'create' };
    const form = peekForm(target);
    if (form === undefined) return { ok: true, value: null };
    const made = await api.planOfKey(form.key.current());
    if (!made.ok) return made.code === GONE ? { ok: true, value: null } : made;
    if (peekForm(target) === form) forgetForm(target);
    return made;
}
