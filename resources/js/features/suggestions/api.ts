// The routes of the drafted week (docs/architecture/memory.md). Every reply is checked before the rest of the page sees it.

import { isChange, isChat, isTurn } from '../agent/api';
import type { Sent, Undone } from '../agent/api';
import { isTag } from '../calendar/api';
import { GENERIC, GONE, OFFLINE, UNREADABLE, isRecord, isString, mayBeStored, send } from '@/lib/http';
import type { Failure, Outcome } from '@/lib/http';
import type { Suggestion } from '@/types';

export { GONE, OFFLINE, UNREADABLE, mayBeStored };
export type { Failure, Outcome };

/** A date the browser can read; one it cannot would break whatever formats it. */
const isDate = (value: unknown): value is string => isString(value) && !Number.isNaN(Date.parse(value));
const isNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);

export function isSuggestion(value: unknown): value is Suggestion {
    return (
        isRecord(value) &&
        isString(value.id) &&
        (value.taskId === null || isString(value.taskId)) &&
        isString(value.title) &&
        isDate(value.dueOn) &&
        isNumber(value.startMinute) &&
        isNumber(value.durationMinutes) &&
        (value.tag === null || isTag(value.tag)) &&
        isString(value.why)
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

export type SuggestionsApi = {
    draftWeek: (weekStart: string) => Promise<Outcome<Sent>>;
    listSuggestions: (from: string, to: string) => Promise<Outcome<Suggestion[]>>;
    accept: (ids: string[]) => Promise<Outcome<Undone>>;
    dismiss: (ids: string[]) => Promise<Outcome>;
};

export const suggestionsApi: SuggestionsApi = {
    draftWeek: (weekStart) =>
        checked(send('POST', '/week-draft', { weekStart }), (body) =>
            isChat(body.chat) && isTurn(body.turn) ? { chat: body.chat, turn: body.turn } : null,
        ),
    listSuggestions: (from, to) =>
        checked(send('GET', `/suggestions?from=${from}&to=${to}`), (body) =>
            Array.isArray(body.suggestions) && body.suggestions.every(isSuggestion) ? body.suggestions : null,
        ),
    accept: (ids) =>
        checked(send('POST', '/suggestions/accept', { ids }), (body) =>
            Array.isArray(body.changes) && body.changes.every(isChange) && typeof body.left === 'number'
                ? { changes: body.changes, left: body.left }
                : null,
        ),
    dismiss: async (ids) => {
        const result = await send('POST', '/suggestions/dismiss', { ids });
        return result.ok ? { ok: true, value: undefined } : result;
    },
};
