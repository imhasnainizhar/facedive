// The open suggestions of the week on screen, and what the person does with them (BH-MEM-19). One store per signed-in
// person; the calendar says which days it shows.

import { useEffect, useSyncExternalStore } from 'react';
import { agentApi } from '../agent/api';
import type { AgentApi, Undone } from '../agent/api';
import { agentOf } from '../agent/store';
import { suggestionsApi } from './api';
import type { Outcome, SuggestionsApi } from './api';
import type { Change, Suggestion } from '@/types';

export type Days = { from: string; to: string };

type State = { suggestions: readonly Suggestion[]; busy: ReadonlySet<string> };

const EMPTY: State = { suggestions: [], busy: new Set() };

type Options = {
    api?: Pick<SuggestionsApi, 'listSuggestions' | 'accept' | 'dismiss'>;
    undoChange?: AgentApi['undoChange'];
    /** Shows what the server changed on the calendar and in the chat. */
    applied: (changes: readonly Change[]) => void;
};

export type SuggestionsStore = ReturnType<typeof createSuggestions>;

export function createSuggestions({ api = suggestionsApi, undoChange = agentApi.undoChange, applied }: Options) {
    let state = EMPTY;
    let days: Days | null = null;
    let ended = false;
    let asked = 0;
    /** Replies to questions asked up to this one are out of date. */
    let shown = 0;
    const listeners = new Set<() => void>();

    function set(next: Partial<State>) {
        state = { ...state, ...next };
        for (const listener of listeners) listener();
    }

    async function load(): Promise<void> {
        const wanted = days;
        if (ended || wanted === null) return;
        const mine = ++asked;
        const result = await api.listSuggestions(wanted.from, wanted.to);
        // A failed read keeps what is shown.
        if (ended || !result.ok || days !== wanted || mine <= shown) return;
        shown = mine;
        set({ suggestions: result.value });
    }

    /** Sends one decision; null when there is nobody left to tell, or the same one is already on its way. */
    async function decide<T>(ids: string[], send: () => Promise<Outcome<T>>): Promise<Outcome<T> | null> {
        if (ended || ids.some((id) => state.busy.has(id))) return null;
        set({ busy: new Set([...state.busy, ...ids]) });
        const result = await send();
        if (ended) return null;
        const busy = new Set(state.busy);
        ids.forEach((id) => busy.delete(id));
        if (result.ok) {
            shown = asked;
            set({ busy, suggestions: state.suggestions.filter(({ id }) => !ids.includes(id)) });
        } else {
            set({ busy });
        }
        // Also after a refusal: it was answered elsewhere, or replaced. Some of those accepted may be left.
        void load();
        return result;
    }

    return {
        read: () => state,
        subscribe: (listener: () => void) => {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        watch(next: Days) {
            if (days?.from !== next.from || days.to !== next.to) {
                days = next;
                set({ suggestions: [] });
            }
            void load();
        },
        unwatch() {
            days = null;
        },
        refresh: load,
        async accept(ids: string[]): Promise<Outcome<Undone> | null> {
            const result = await decide(ids, () => api.accept(ids));
            if (result?.ok === true) applied(result.value.changes);
            return result;
        },
        dismiss: (ids: string[]) => decide(ids, () => api.dismiss(ids)),
        /** Undoes what accepting did; returns the server's sentence when something could not be undone. */
        async undo(changes: readonly Change[]): Promise<string | null> {
            let refused: string | null = null;
            for (const change of changes) {
                if (ended) return null;
                const result = await undoChange(change.id);
                if (ended) return null;
                if (result.ok) applied([result.value]);
                else refused = result.message;
            }
            void load();
            return refused;
        },
        end() {
            ended = true;
            state = EMPTY;
            for (const listener of listeners) listener();
        },
    };
}

let current: { owner: string; store: SuggestionsStore } | null = null;

function storeFor(owner: string): SuggestionsStore {
    if (current?.owner !== owner) {
        current?.store.end();
        current = {
            owner,
            store: createSuggestions({ applied: (changes) => agentOf(owner).actions.applied(changes) }),
        };
    }
    return current.store;
}

export function closeSuggestions(): void {
    current?.store.end();
    current = null;
}

/** What tells that a draft may have written more, or a deleted chat taken some away. */
function agentMark(owner: string): string {
    const { runningId, turns, chats } = agentOf(owner).read();
    const activity = turns.find(({ id }) => id === runningId)?.activity ?? '';
    return `${runningId ?? ''} ${activity} ${chats.length}`;
}

/** `days` is null where there are no suggestions: on the platform. */
export function useSuggestions(owner: string, days: Days | null) {
    const store = storeFor(owner);
    const state = useSyncExternalStore(store.subscribe, store.read, () => EMPTY);
    const from = days?.from;
    const to = days?.to;

    useEffect(() => {
        if (from === undefined || to === undefined) return;
        store.watch({ from, to });
        let mark = agentMark(owner);
        const stop = agentOf(owner).subscribe(() => {
            const now = agentMark(owner);
            if (now === mark) return;
            mark = now;
            void store.refresh();
        });
        return () => {
            stop();
            store.unwatch();
        };
    }, [store, owner, from, to]);

    return {
        ...state,
        accept: (ids: string[]) => store.accept(ids),
        dismiss: (ids: string[]) => store.dismiss(ids),
        undo: (changes: readonly Change[]) => store.undo(changes),
    };
}
