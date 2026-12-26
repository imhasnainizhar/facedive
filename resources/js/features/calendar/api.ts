// The task and event actions of docs/architecture/interface-contract.md. Every reply is checked before the rest of
// the page sees it.

import type { ItemKind, ItemOf } from './kinds';
import type { Event, Limit, Tag, Task } from '@/types';

export type Failure = { ok: false; message: string; code: string | null };
export type Outcome<T = undefined> = { ok: true; value: T } | Failure;

/** The code of a failure that says the item is no longer there. */
export const GONE = 'gone';

const TAGS: readonly string[] = ['work', 'personal', 'admin', 'health'];

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null;
}

function isNullable<T>(value: unknown, test: (item: unknown) => item is T): value is T | null {
    return value === null || test(value);
}

const isString = (value: unknown): value is string => typeof value === 'string';
const isNumber = (value: unknown): value is number => typeof value === 'number';
const isTag = (value: unknown): value is Tag => isString(value) && TAGS.includes(value);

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
        isNullable(value.doneAt, isString)
    );
}

export function isEvent(value: unknown): value is Event {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.title) &&
        isString(value.startsAt) &&
        isString(value.endsAt) &&
        (value.source === 'own' || value.source === 'google')
    );
}

function isLimit(value: unknown): value is Limit {
    return isRecord(value) && isNumber(value.used) && isNumber(value.max);
}

function xsrfToken(): string {
    const match = /(?:^|; )XSRF-TOKEN=([^;]*)/.exec(document.cookie);
    return match?.[1] === undefined ? '' : decodeURIComponent(match[1]);
}

const GENERIC = 'Something went wrong. Please try again.';

function failure(status: number, body: unknown): Failure {
    if (status === 404) return { ok: false, message: 'That item no longer exists.', code: GONE };
    if (isRecord(body) && isString(body.message) && body.message !== '') {
        return { ok: false, message: body.message, code: isString(body.code) ? body.code : null };
    }
    if (status === 403) return { ok: false, message: 'You cannot change this item.', code: null };
    return { ok: false, message: GENERIC, code: null };
}

async function send(method: string, path: string, body?: unknown): Promise<Outcome<unknown>> {
    let response: Response;
    let text: string;
    try {
        response = await fetch(path, {
            method,
            credentials: 'same-origin',
            headers: {
                Accept: 'application/json',
                'Content-Type': 'application/json',
                'X-Requested-With': 'XMLHttpRequest',
                'X-XSRF-TOKEN': xsrfToken(),
            },
            body: body === undefined ? null : JSON.stringify(body),
        });
        text = await response.text();
    } catch {
        return { ok: false, message: 'Could not reach the server. Check your connection and try again.', code: null };
    }

    let parsed: unknown = null;
    if (text !== '') {
        try {
            parsed = JSON.parse(text);
        } catch {
            parsed = null;
        }
    }
    return response.ok ? { ok: true, value: parsed } : failure(response.status, parsed);
}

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

async function nothing(sending: Promise<Outcome<unknown>>): Promise<Outcome> {
    const result = await sending;
    return result.ok ? { ok: true, value: undefined } : result;
}

type KindApi<K extends ItemKind> = {
    create: (key: string, fields: FieldsOf[K]) => Promise<Outcome<Saved<ItemOf[K]>>>;
    update: (id: string, patch: PatchOf[K]) => Promise<Outcome<Saved<ItemOf[K]>>>;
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
        update: (id, patch) => oneEvent(send('PATCH', `/events/${id}`, patch)),
        remove: (id) => nothing(send('DELETE', `/events/${id}`)),
        restore: (id) => oneEvent(send('POST', `/events/${id}/restore`)),
    },
};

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
