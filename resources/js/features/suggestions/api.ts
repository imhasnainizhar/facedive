// The routes of the drafted week (docs/architecture/memory.md). Every reply is checked before the rest of the page sees it.

import { isChange, isChat, isTurn } from '../agent/api';
import type { Sent, Undone } from '../agent/api';
import { isTag } from '../calendar/api';
import { checked, done, isDate, isNumber, isRecord, isString, send } from '@/lib/http';
import type { Outcome } from '@/lib/http';
import type { Suggestion } from '@/types';

export type { Outcome };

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
    dismiss: (ids) => done(send('POST', '/suggestions/dismiss', { ids })),
};
