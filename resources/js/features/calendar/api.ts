// The task and event actions of docs/architecture/interface-contract.md. Every reply is checked before the rest of
// the page sees it.

import type { ItemKind, ItemOf } from './kinds';
import { isTaskFile } from '@/features/connections/api';
import { GENERIC, GONE, isRecord, isString, loadPageProps, send as request } from '@/lib/http';
import type { Failure, Outcome } from '@/lib/http';
import type { Event, Limit, Tag, Task } from '@/types';

export { GONE };
/** The code of an event save refused because Google holds a later change (BR-GOO-06). */
export const CHANGED_IN_GOOGLE = 'changed_in_google';
export type { Failure, Outcome };

const TAGS: readonly string[] = ['work', 'personal', 'admin', 'health'];
const READ_ONLY: readonly string[] = ['repeats', 'guests', 'not_yours', 'birthday'];

const isReadOnlyWhy = (value: unknown): value is Event['readOnlyWhy'] => isString(value) && READ_ONLY.includes(value);

function isNullable<T>(value: unknown, test: (item: unknown) => item is T): value is T | null {
    return value === null || test(value);
}

const isNumber = (value: unknown): value is number => typeof value === 'number';
export const isTag = (value: unknown): value is Tag => isString(value) && TAGS.includes(value);

export function isTask(value: unknown): value is Task {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.title) &&
        (value.status === 'todo' || value.status === 'done') &&
        isNullable(value.dueOn, isString) &&
        isNullable(value.startMinute, isNumber) &&
        isNullable(value.durationMinutes, isNumber) &&
        isNullable(value.tag, isTag) &&
        isNullable(value.doneAt, isString) &&
        Array.isArray(value.files) &&
        value.files.every(isTaskFile)
    );
}

export function isEvent(value: unknown): value is Event {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.title) &&
        isString(value.startsAt) &&
        isString(value.endsAt) &&
        (value.source === 'own' || value.source === 'google') &&
        typeof value.allDay === 'boolean' &&
        typeof value.editable === 'boolean' &&
        isNullable(value.readOnlyWhy, isReadOnlyWhy) &&
        isNullable(value.link, isString)
    );
}

function isLimit(value: unknown): value is Limit {
    return isRecord(value) && isNumber(value.used) && isNumber(value.max);
}

const send = (method: string, path: string, body?: unknown) =>
    request(method, path, body, {
        gone: 'That item no longer exists.',
        forbidden: 'You cannot change this item.',
    });

function unexpected(): Failure {
    return { ok: false, message: GENERIC, code: null };
}

export type TaskFields = Pick<Task, 'title' | 'dueOn' | 'startMinute' | 'durationMinutes' | 'tag'>;
export type EventFields = Pick<Event, 'title' | 'startsAt' | 'endsAt'>;

export type FieldsOf = { task: TaskFields; event: EventFields };
export type PatchOf = { task: Partial<TaskFields & Pick<Task, 'status'>>; event: Partial<EventFields> };

export type Saved<T> = { item: T; limit: Limit | null };

async function oneTask(sending: Promise<Outcome<unknown>>): Promise<Outcome<Saved<Task>>> {
    const result = await sending;
    if (!result.ok) return result;
    const body = result.value;
    if (isRecord(body) && isTask(body.task)) {
        return { ok: true, value: { item: body.task, limit: isLimit(body.limit) ? body.limit : null } };
    }
    return unexpected();
}

async function oneEvent(sending: Promise<Outcome<unknown>>): Promise<Outcome<Saved<Event>>> {
    const result = await sending;
    if (!result.ok) return result;
    const body = result.value;
    return isRecord(body) && isEvent(body.event)
        ? { ok: true, value: { item: body.event, limit: null } }
        : unexpected();
}

/** Google's version of the event, when the save was refused for it. */
export function googleVersion({ body }: Failure): Event | null {
    return isRecord(body) && body.code === CHANGED_IN_GOOGLE && isEvent(body.item) ? body.item : null;
}

function inOurWords<T>(result: Outcome<T>): Outcome<T> {
    if (result.ok || googleVersion(result) === null) return result;
    const message = 'This event was changed since you opened it. The newer version is shown now.';
    return { ...result, code: CHANGED_IN_GOOGLE, message };
}

async function nothing(sending: Promise<Outcome<unknown>>): Promise<Outcome> {
    const result = await sending;
    return result.ok ? { ok: true, value: undefined } : result;
}

type KindApi<K extends ItemKind> = {
    create: (key: string, fields: FieldsOf[K]) => Promise<Outcome<Saved<ItemOf[K]>>>;
    /** `seen`: what an event held, field for field of the patch, when the person was shown it. */
    update: (id: string, patch: PatchOf[K], seen?: Partial<EventFields>) => Promise<Outcome<Saved<ItemOf[K]>>>;
    remove: (id: string) => Promise<Outcome>;
    restore: (id: string) => Promise<Outcome<Saved<ItemOf[K]>>>;
};
export type ItemApi = { [K in ItemKind]: KindApi<K> };

export const itemApi: ItemApi = {
    task: {
        create: (key, fields) => oneTask(send('POST', '/tasks', { key, ...nullsOmitted(fields) })),
        update: (id, patch) => oneTask(send('PATCH', `/tasks/${id}`, patch)),
        remove: (id) => nothing(send('DELETE', `/tasks/${id}`)),
        restore: (id) => oneTask(send('POST', `/tasks/${id}/restore`)),
    },
    event: {
        create: (key, fields) => oneEvent(send('POST', '/events', { key, ...fields })),
        update: async (id, patch, seen) => {
            const body = seen === undefined ? patch : { ...patch, seen };
            return inOurWords(await oneEvent(send('PATCH', `/events/${id}`, body)));
        },
        remove: (id) => nothing(send('DELETE', `/events/${id}`)),
        restore: (id) => oneEvent(send('POST', `/events/${id}/restore`)),
    },
};

export type Week = { events: Event[]; tasks: Task[] };

/** The week as the server holds it now, for the page that already shows it: its events, and every task it lists. */
export async function fetchWeek(week: string, version: string | null): Promise<Outcome<Week>> {
    const result = await loadPageProps(`/calendar?week=${week}`, version);
    if (!result.ok) return result;
    const { events, tasks, listTasks } = result.value;
    if (
        Array.isArray(events) &&
        events.every(isEvent) &&
        Array.isArray(tasks) &&
        tasks.every(isTask) &&
        Array.isArray(listTasks) &&
        listTasks.every(isTask)
    ) {
        return { ok: true, value: { events, tasks: [...tasks, ...listTasks] } };
    }
    return unexpected();
}

export type DonePage = { tasks: Task[]; moreDone: string | null };

/** The done tasks after `cursor`, latest first (BH-TSK-18). */
export async function fetchDone(cursor: string): Promise<Outcome<DonePage>> {
    const result = await send('GET', `/tasks/done?before=${encodeURIComponent(cursor)}`);
    if (!result.ok) return result;
    const body = result.value;
    if (
        isRecord(body) &&
        Array.isArray(body.tasks) &&
        body.tasks.every(isTask) &&
        isNullable(body.moreDone, isString)
    ) {
        return { ok: true, value: { tasks: body.tasks, moreDone: body.moreDone } };
    }
    return unexpected();
}

/** A new task leaves out what it does not have; the contract's `?` fields are absent, not null. */
function nullsOmitted(fields: TaskFields): Partial<TaskFields> {
    const kept: Partial<TaskFields> = { title: fields.title };
    if (fields.dueOn !== null) kept.dueOn = fields.dueOn;
    if (fields.startMinute !== null) kept.startMinute = fields.startMinute;
    if (fields.durationMinutes !== null) kept.durationMinutes = fields.durationMinutes;
    if (fields.tag !== null) kept.tag = fields.tag;
    return kept;
}
