// The memory routes of docs/architecture/memory.md. Every reply is checked before the rest of the page sees it.

import { GENERIC, GONE, OFFLINE, UNREADABLE, isRecord, isString, mayBeStored, send } from '@/lib/http';
import type { Failure, Outcome } from '@/lib/http';
import type { Habit, Memory, MemoryKind, MemorySource, Remembered } from '@/types';

export { GONE, OFFLINE, UNREADABLE, mayBeStored };
export type { Failure, Outcome };

/** `MemoryKind` and `MemorySource` in types.ts are derived from these lists. */
export const MEMORY_KINDS = ['preference', 'episode'] as const;
export const MEMORY_SOURCES = ['chat', 'person'] as const;

const isKind = (value: unknown): value is MemoryKind => MEMORY_KINDS.some((kind) => kind === value);
const isSource = (value: unknown): value is MemorySource => MEMORY_SOURCES.some((source) => source === value);

/** A date the browser can read; one it cannot would break whatever formats it. */
const isDate = (value: unknown): value is string => isString(value) && !Number.isNaN(Date.parse(value));

export function isMemory(value: unknown): value is Memory {
    return (
        isRecord(value) &&
        isString(value.id) &&
        isKind(value.kind) &&
        isString(value.text) &&
        (value.happenedOn === null || isDate(value.happenedOn)) &&
        isSource(value.source) &&
        isDate(value.updatedAt)
    );
}

export function isHabit(value: unknown): value is Habit {
    return isRecord(value) && isString(value.text) && isString(value.basis);
}

export function isRemembered(value: unknown): value is Remembered {
    return isRecord(value) && isString(value.id) && isString(value.text) && typeof value.forgotten === 'boolean';
}

const unexpected: Failure = { ok: false, message: GENERIC, code: UNREADABLE };

async function oneMemory(sending: Promise<Outcome<unknown>>): Promise<Outcome<Memory>> {
    const result = await sending;
    if (!result.ok) return result;
    const memory = isRecord(result.value) ? result.value.memory : null;
    return isMemory(memory) ? { ok: true, value: memory } : unexpected;
}

async function done(sending: Promise<Outcome<unknown>>): Promise<Outcome> {
    const result = await sending;
    return result.ok ? { ok: true, value: undefined } : result;
}

/** The body of POST /memories and PATCH /memories/{id}; `happenedOn` goes with an episode only. */
export type MemoryInput = { kind: MemoryKind; text: string; happenedOn?: string };
export type MemorySwitches = { learns?: boolean; uses?: boolean };

export type MemoryApi = {
    addMemory: (memory: MemoryInput) => Promise<Outcome<Memory>>;
    editMemory: (id: string, memory: MemoryInput) => Promise<Outcome<Memory>>;
    deleteMemory: (id: string) => Promise<Outcome>;
    deleteAll: () => Promise<Outcome>;
    saveSwitches: (switches: MemorySwitches) => Promise<Outcome>;
    noteOnline: () => Promise<Outcome>;
};

export const memoryApi: MemoryApi = {
    addMemory: (memory) => oneMemory(send('POST', '/memories', memory)),
    editMemory: (id, memory) => oneMemory(send('PATCH', `/memories/${id}`, memory)),
    deleteMemory: (id) => done(send('DELETE', `/memories/${id}`)),
    deleteAll: () => done(send('DELETE', '/memories')),
    saveSwitches: (switches) => done(send('PATCH', '/settings/memory', switches)),
    noteOnline: () => done(send('POST', '/online')),
};
