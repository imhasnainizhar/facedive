// The task and event actions of docs/architecture/interface-contract.md. Every reply is checked before the rest of
// the page sees it.

import type { Event, Limit, Tag, Task } from '@/types';

export type Outcome<T = undefined> = { ok: true; value: T } | { ok: false; message: string; code: string | null };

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
        isNullable(value.tag, isTag)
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

function failure(status: number, body: unknown): { ok: false; message: string; code: string | null } {
    if (isRecord(body) && isString(body.message) && body.message !== '') {
        return { ok: false, message: body.message, code: isString(body.code) ? body.code : null };
    }
    if (status === 404) return { ok: false, message: 'That item no longer exists.', code: null };
    if (status === 403) return { ok: false, message: 'You cannot change this item.', code: null };
    return { ok: false, message: GENERIC, code: null };
}

async function send(method: string, path: string, body?: unknown): Promise<Outcome<unknown>> {
    let response: Response;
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
    } catch {
        return { ok: false, message: 'Could not reach the server. Check your connection and try again.', code: null };
    }

    const text = await response.text();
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

function unexpected(): { ok: false; message: string; code: null } {
    return { ok: false, message: GENERIC, code: null };
}

export type TaskFields = Pick<Task, 'title' | 'dueOn' | 'startMinute' | 'durationMinutes' | 'tag'>;
export type EventFields = Pick<Event, 'title' | 'startsAt' | 'endsAt'>;

async function oneTask(sending: Promise<Outcome<unknown>>): Promise<Outcome<{ task: Task; limit: Limit | null }>> {
    const result = await sending;
    if (!result.ok) return result;
    const body = result.value;
    if (isRecord(body) && isTask(body.task)) {
        return { ok: true, value: { task: body.task, limit: isLimit(body.limit) ? body.limit : null } };
    }
    return unexpected();
}

async function oneEvent(sending: Promise<Outcome<unknown>>): Promise<Outcome<Event>> {
    const result = await sending;
    if (!result.ok) return result;
    const body = result.value;
    return isRecord(body) && isEvent(body.event) ? { ok: true, value: body.event } : unexpected();
}

async function nothing(sending: Promise<Outcome<unknown>>): Promise<Outcome> {
    const result = await sending;
    return result.ok ? { ok: true, value: undefined } : result;
}

export const api = {
    createTask: (key: string, fields: TaskFields) => oneTask(send('POST', '/tasks', { key, ...nullsOmitted(fields) })),
    updateTask: (id: string, patch: Partial<TaskFields> & { status?: Task['status'] }) =>
        oneTask(send('PATCH', `/tasks/${id}`, patch)),
    deleteTask: (id: string) => nothing(send('DELETE', `/tasks/${id}`)),
    restoreTask: (id: string) => oneTask(send('POST', `/tasks/${id}/restore`)),
    createEvent: (key: string, fields: EventFields) => oneEvent(send('POST', '/events', { key, ...fields })),
    updateEvent: (id: string, patch: Partial<EventFields>) => oneEvent(send('PATCH', `/events/${id}`, patch)),
    deleteEvent: (id: string) => nothing(send('DELETE', `/events/${id}`)),
    restoreEvent: (id: string) => oneEvent(send('POST', `/events/${id}/restore`)),
};

/** A new task leaves out what it does not have; the contract's `?` fields are absent, not null. */
function nullsOmitted(fields: TaskFields): Partial<TaskFields> {
    const kept: Partial<TaskFields> = { title: fields.title };
    if (fields.dueOn !== null) kept.dueOn = fields.dueOn;
    if (fields.startMinute !== null) kept.startMinute = fields.startMinute;
    if (fields.durationMinutes !== null) kept.durationMinutes = fields.durationMinutes;
    if (fields.tag !== null) kept.tag = fields.tag;
    return kept;
}
