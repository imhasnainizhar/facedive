// The agent routes of docs/architecture/agent.md. Every reply is checked before the rest of the page sees it.

import { isEvent, isTask } from '../calendar/api';
import { isRemembered } from '../memory/api';
import { GENERIC, GONE, OFFLINE, UNREADABLE, isRecord, isString, mayBeStored, send } from '@/lib/http';
import type { Failure, Outcome } from '@/lib/http';
import type { Change, Chat, Model, NoticeCode, Part, Provider, Turn } from '@/types';

export { GONE, OFFLINE, UNREADABLE, mayBeStored };
export type { Failure, Outcome };

/** Every provider, in the order a picker shows them. `Provider` in types.ts is derived from this list. */
export const PROVIDERS = ['anthropic', 'openai', 'google', 'local'] as const;

export const PROVIDER_NAMES: Record<Provider, string> = {
    anthropic: 'Anthropic',
    openai: 'OpenAI',
    google: 'Google',
    local: 'Local models',
};

const NOTICES: readonly NoticeCode[] = [
    'key_refused',
    'no_credit',
    'rate_limited',
    'unavailable',
    'declined',
    'too_long',
    'model_gone',
    'no_key',
    'step_limit',
    'length_limit',
    'interrupted',
    'other',
];

export function isProvider(value: unknown): value is Provider {
    return PROVIDERS.some((provider) => provider === value);
}

export function isModel(value: unknown): value is Model {
    return isRecord(value) && isString(value.id) && isString(value.name) && isProvider(value.provider);
}

/** A date the browser can read; one it cannot would break whatever formats it. */
const isDate = (value: unknown): value is string => isString(value) && !Number.isNaN(Date.parse(value));

export function isChat(value: unknown): value is Chat {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isString(value.title) &&
        isModel(value.model) &&
        isDate(value.updatedAt)
    );
}

export function isChange(value: unknown): value is Change {
    if (!isRecord(value)) return false;
    const { item } = value;
    return (
        isString(value.id) &&
        (value.action === 'add' || value.action === 'edit' || value.action === 'delete') &&
        (value.itemKind === 'task' || value.itemKind === 'event') &&
        isString(value.itemId) &&
        isString(value.title) &&
        isString(value.detail) &&
        (value.state === 'asked' || value.state === 'applied' || value.state === 'undone' || value.state === 'kept') &&
        typeof value.undoable === 'boolean' &&
        (item === null || (value.itemKind === 'task' ? isTask(item) : isEvent(item)))
    );
}

function isPart(value: unknown): value is Part {
    if (!isRecord(value)) return false;
    if (value.kind === 'memory') return isRemembered(value.memory);
    return value.kind === 'text' ? isString(value.text) : value.kind === 'change' && isChange(value.change);
}

export function isTurn(value: unknown): value is Turn {
    if (!isRecord(value)) return false;
    const { notice } = value;
    return (
        isString(value.id) &&
        isString(value.chatId) &&
        isString(value.message) &&
        (value.status === 'running' ||
            value.status === 'done' ||
            value.status === 'stopped' ||
            value.status === 'failed') &&
        (value.activity === null || isString(value.activity)) &&
        Array.isArray(value.parts) &&
        value.parts.every(isPart) &&
        (notice === null ||
            (isRecord(notice) && NOTICES.includes(notice.code as NoticeCode) && isString(notice.message))) &&
        isDate(value.createdAt)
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

export type Sent = { chat: Chat; turn: Turn };
/** `unreadable`: the ids of turns the server sent that this page does not understand (an update may have added a value). */
export type Opened = { chat: Chat; turns: Turn[]; unreadable?: string[] };
export type Undone = { changes: Change[]; left: number };
export type NewTurn = { key: string; chatId: string | null; message: string; model: Model | null };

export type AgentApi = {
    sendTurn: (turn: NewTurn) => Promise<Outcome<Sent>>;
    stopTurn: (id: string) => Promise<Outcome<Turn>>;
    undoTurn: (id: string) => Promise<Outcome<Undone>>;
    undoChange: (id: string) => Promise<Outcome<Change>>;
    answerChange: (id: string, remove: boolean) => Promise<Outcome<Change>>;
    listChats: () => Promise<Outcome<Chat[]>>;
    openChat: (id: string) => Promise<Outcome<Opened>>;
    deleteChat: (id: string) => Promise<Outcome>;
};

/** A delete the person said yes to, refused because the item is no longer the one that was asked about. */
export function notDeleted(result: Outcome<Change>, { itemKind }: Change, asker: string): Outcome<Change> {
    if (result.ok || result.code !== 'changed_since') return result;
    return {
        ...result,
        message: `This ${itemKind} has changed since ${asker} asked. Nothing was deleted: keep it, or ask for the deletion again.`,
    };
}

const oneChange = (body: Record<string, unknown>) => (isChange(body.change) ? body.change : null);

function unreadableIds(turns: readonly unknown[]): string[] {
    return turns.flatMap((each) => (!isTurn(each) && isRecord(each) && isString(each.id) ? [each.id] : []));
}

export const agentApi: AgentApi = {
    sendTurn: ({ key, chatId, message, model }) =>
        checked(
            send('POST', '/agent/turns', { key, chatId: chatId ?? undefined, message, model: model ?? undefined }),
            (body) => (isChat(body.chat) && isTurn(body.turn) ? { chat: body.chat, turn: body.turn } : null),
        ),
    stopTurn: (id) =>
        checked(send('POST', `/agent/turns/${id}/stop`), (body) => (isTurn(body.turn) ? body.turn : null)),
    undoTurn: (id) =>
        checked(send('POST', `/agent/turns/${id}/undo`), (body) =>
            Array.isArray(body.changes) && body.changes.every(isChange) && typeof body.left === 'number'
                ? { changes: body.changes, left: body.left }
                : null,
        ),
    undoChange: (id) => checked(send('POST', `/agent/changes/${id}/undo`), oneChange),
    answerChange: (id, remove) => checked(send('POST', `/agent/changes/${id}/answer`, { delete: remove }), oneChange),
    listChats: () =>
        checked(send('GET', '/agent/chats'), (body) => (Array.isArray(body.chats) ? body.chats.filter(isChat) : null)),
    openChat: (id) =>
        checked(send('GET', `/agent/chats/${id}`), (body) =>
            isChat(body.chat) && Array.isArray(body.turns)
                ? { chat: body.chat, turns: body.turns.filter(isTurn), unreadable: unreadableIds(body.turns) }
                : null,
        ),
    deleteChat: async (id) => {
        const result = await send('DELETE', `/agent/chats/${id}`);
        return result.ok ? { ok: true, value: undefined } : result;
    },
};
