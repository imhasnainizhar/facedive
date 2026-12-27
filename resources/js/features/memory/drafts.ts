// What was typed into the memory forms and not yet saved, held outside Settings so that it outlives the section and
// the dialog.

import { newKey } from '../calendar/form';
import { memoryApi } from './api';
import type { MemoryApi, MemoryInput } from './api';
import type { Outcome } from '@/lib/http';
import type { Memory, MemoryKind } from '@/types';

export type MemoryValues = { kind: MemoryKind; text: string; happenedOn: string };
export type MemoryDraft = MemoryValues & { key: string };
type State = { open: string | null; drafts: Readonly<Record<string, MemoryDraft>> };

/** The form that adds one; the others go by the id of their memory. */
export const NEW = 'new';
const EMPTY: State = { open: null, drafts: {} };

function inputOf({ kind, text, happenedOn }: MemoryValues): MemoryInput {
    return { kind, text: text.trim(), ...(kind === 'episode' ? { happenedOn } : {}) };
}

function says(memory: Memory, input: MemoryInput): boolean {
    return (
        memory.kind === input.kind &&
        memory.text === input.text &&
        (memory.happenedOn ?? undefined) === input.happenedOn
    );
}

function sameValues(a: MemoryValues, b: MemoryValues): boolean {
    return a.kind === b.kind && a.text === b.text && a.happenedOn === b.happenedOn;
}

type Options = { api?: Pick<MemoryApi, 'addMemory' | 'editMemory'>; key?: () => string };

export type Drafts = ReturnType<typeof createDrafts>;

export function createDrafts({ api = memoryApi, key = newKey }: Options = {}) {
    let state = EMPTY;
    const listeners = new Set<() => void>();

    function set(next: State) {
        state = next;
        for (const listener of listeners) listener();
    }

    function write(id: string, values: MemoryValues): MemoryDraft {
        const draft = { ...values, key: state.drafts[id]?.key ?? key() };
        set({ ...state, drafts: { ...state.drafts, [id]: draft } });
        return draft;
    }

    function drop(gone: (id: string) => boolean) {
        set({
            open: state.open !== null && gone(state.open) ? null : state.open,
            drafts: Object.fromEntries(Object.entries(state.drafts).filter(([id]) => !gone(id))),
        });
    }

    return {
        read: () => state,
        subscribe: (listener: () => void) => {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        open: (id: string) => set({ ...state, open: id }),
        write,
        cancel: (id: string) => drop((each) => each === id),
        /** Deleted memories, or all of them (null): what was typed to change them goes, a new one stays. */
        forget(id: string | null) {
            drop((each) => (id === null ? each !== NEW : each === id));
            if (id === null) set({ ...state, open: null });
        },
        async save(id: string, values: MemoryValues): Promise<Outcome<Memory>> {
            const sent = write(id, values);
            const input = inputOf(values);
            let result =
                id === NEW ? await api.addMemory({ key: sent.key, ...input }) : await api.editMemory(id, input);
            // The key had already stored what was typed before a lost reply.
            if (id === NEW && result.ok && !says(result.value, input)) {
                result = await api.editMemory(result.value.id, input);
            }
            const now = state.drafts[id];
            // Another key: this one is stored and done with, and a new memory was begun since.
            if (!result.ok || now?.key !== sent.key) return result;
            if (sameValues(now, sent)) drop((each) => each === id);
            // Typed on while it was on its way: that is another memory.
            else if (id === NEW) set({ ...state, drafts: { ...state.drafts, [id]: { ...now, key: key() } } });
            return result;
        },
    };
}

let current: { owner: string; drafts: Drafts } | null = null;

export function draftsOf(owner: string): Drafts {
    if (current?.owner !== owner) current = { owner, drafts: createDrafts() };
    return current.drafts;
}

export function closeDrafts(): void {
    current = null;
}
