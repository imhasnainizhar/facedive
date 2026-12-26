// The agent as the page sees it: the chats, the open chat, the draft and what the agent changed. It lives above the
// page, so a move to another page, a closed panel or another week keeps the chat and what was typed. Changes the
// agent makes reach the calendar as they happen (BH-AGT-10, BH-CAL-05).

import { usePage } from '@inertiajs/react';
import { useEffect, useSyncExternalStore } from 'react';
import { useToast } from '@/components/ui';
import { newKey } from '../calendar/form';
import type { ItemKind, ItemOf } from '../calendar/kinds';
import { storeOf } from '../calendar/store';
import { agentApi, GONE, OFFLINE } from './api';
import type { AgentApi, Outcome } from './api';
import { followTurn } from './live';
import type { Follow } from './live';
import type { Change, Chat, Model, Part, SharedProps, Turn } from '@/types';

export type AgentState = {
    chats: readonly Chat[];
    chat: Chat | null;
    turns: readonly Turn[];
    draft: string;
    sending: boolean;
    /** The model the person chose for the next message; null leaves it to the chat's own. */
    picked: Model | null;
    isOpen: boolean;
};

const EMPTY: AgentState = { chats: [], chat: null, turns: [], draft: '', sending: false, picked: null, isOpen: false };

export const isRunning = (turns: readonly Turn[]): boolean => turns.some((turn) => turn.status === 'running');

/** Only an applied or undone change moves an item; asked and kept leave it as it is. */
const MOVES_ITEM: readonly Change['state'][] = ['applied', 'undone'];

export function canSendFrom({ draft, sending, turns }: AgentState): boolean {
    return draft.trim() !== '' && !sending && !isRunning(turns);
}

/** The calendar's side of the agent: what the server says an item is now, or null once it is gone. */
export type Calendar = {
    applyFromAgent: (kind: ItemKind, id: string, row: ItemOf[ItemKind] | null) => void;
};

export type Options = {
    api?: AgentApi;
    calendar: Calendar;
    key?: () => string;
    follow?: (options: Follow) => () => void;
};

function upsert<T extends { id: string }>(rows: readonly T[], row: T): T[] {
    return rows.some(({ id }) => id === row.id)
        ? rows.map((each) => (each.id === row.id ? row : each))
        : [...rows, row];
}

function withChange(turns: readonly Turn[], change: Change): readonly Turn[] {
    return turns.map((turn) => ({
        ...turn,
        parts: turn.parts.map((part) =>
            part.kind === 'change' && part.change.id === change.id ? { ...part, change } : part,
        ),
    }));
}

export type AgentStore = ReturnType<typeof createAgent>;

export function createAgent({ api = agentApi, calendar, key = newKey, follow = followTurn }: Options) {
    let state = EMPTY;
    let closed = false;
    let views = 0;
    let starting: 'idle' | 'loading' | 'loaded' = 'idle';
    let touched = false;
    /** The key a message was sent with, until the server has answered it: a second press sends the same one. */
    let composed: { key: string; message: string } | null = null;
    const listeners = new Set<() => void>();
    const problems = new Set<(message: string) => void>();
    const watching = new Map<string, () => void>();
    /** Every (change, state) that has reached the calendar. */
    const reached = new Set<string>();
    const answering = new Set<string>();

    function set(next: Partial<AgentState>) {
        state = { ...state, ...next };
        for (const listener of listeners) listener();
    }

    function tell(message: string) {
        for (const listener of problems) listener(message);
    }

    /** Shows what these parts changed on the calendar, once for each (change, state). */
    function reach(parts: readonly Part[]) {
        for (const part of parts) {
            if (part.kind !== 'change') continue;
            const { change } = part;
            const once = `${change.id}:${change.state}`;
            if (reached.has(once) || !MOVES_ITEM.includes(change.state)) continue;
            reached.add(once);
            calendar.applyFromAgent(change.itemKind, change.itemId, change.item);
        }
    }

    function receive(turn: Turn) {
        if (closed) return;
        if (state.chat?.id === turn.chatId) set({ turns: upsert(state.turns, turn) });
        reach(turn.parts);
    }

    function join(turn: Turn) {
        if (turn.status !== 'running' || watching.has(turn.id)) return;
        watching.set(
            turn.id,
            follow({
                id: turn.id,
                read: async () => {
                    const opened = await api.openChat(turn.chatId);
                    if (!opened.ok) return opened;
                    return { ok: true, value: opened.value.turns.find(({ id }) => id === turn.id) ?? null };
                },
                onTurn: (now) => {
                    if (now.status !== 'running') watching.delete(now.id);
                    receive(now);
                },
            }),
        );
    }

    function unwatch(id: string) {
        watching.get(id)?.();
        watching.delete(id);
    }

    function show(chat: Chat, turns: readonly Turn[]) {
        set({ chat, turns, picked: null });
        turns.forEach(join);
    }

    async function start(): Promise<void> {
        if (closed || starting !== 'idle') return;
        starting = 'loading';
        const listed = await api.listChats();
        if (closed) return;
        if (!listed.ok) {
            starting = 'idle';
            return tell(listed.message);
        }
        set({ chats: listed.value });
        const latest = listed.value[0];
        starting = 'loaded';
        if (latest !== undefined && !touched) await openChat(latest.id);
    }

    async function openChat(id: string): Promise<void> {
        if (closed) return;
        touched = true;
        const view = ++views;
        const opened = await api.openChat(id);
        if (closed || view !== views) return;
        if (!opened.ok) return tell(opened.message);
        show(opened.value.chat, opened.value.turns);
    }

    function newChat(): void {
        if (closed) return;
        touched = true;
        views += 1;
        set({ chat: null, turns: [], picked: null });
    }

    async function deleteChat(id: string): Promise<void> {
        if (closed) return;
        const gone = await api.deleteChat(id);
        if (closed) return;
        if (!gone.ok && gone.code !== GONE) return tell(gone.message);
        for (const turn of state.turns) {
            if (turn.chatId === id) unwatch(turn.id);
        }
        const here = state.chat?.id === id;
        if (here) views += 1;
        set({ chats: state.chats.filter((chat) => chat.id !== id), ...(here ? { chat: null, turns: [] } : {}) });
    }

    async function submit(message: string, chatId: string | null, sentWith: string): Promise<Outcome<void>> {
        const view = views;
        set({ sending: true });
        const sent = await api.sendTurn({ key: sentWith, chatId, message, model: state.picked });
        if (closed) return { ok: true, value: undefined };
        set({ sending: false });
        if (!sent.ok) {
            tell(sent.message);
            return sent;
        }
        const { chat, turn } = sent.value;
        set({ chats: [chat, ...state.chats.filter(({ id }) => id !== chat.id)] });
        if (views === view) set({ chat, turns: upsert(state.turns, turn), picked: null });
        join(turn);
        reach(turn.parts);
        return { ok: true, value: undefined };
    }

    async function send(): Promise<void> {
        if (closed || !canSendFrom(state)) return;
        const message = state.draft.trim();
        touched = true;
        if (composed === null || composed.message !== message) composed = { key: key(), message };
        const sent = await submit(message, state.chat?.id ?? null, composed.key);
        if (closed) return;
        // With no answer at all the message may have been stored, so its key stays for the next try.
        if (!sent.ok && sent.code === OFFLINE) return;
        composed = null;
        if (sent.ok && state.draft.trim() === message) set({ draft: '' });
    }

    async function retry(turn: Turn): Promise<void> {
        if (closed || state.sending || isRunning(state.turns)) return;
        await submit(turn.message, turn.chatId, key());
    }

    async function stop(): Promise<void> {
        const running = state.turns.find(({ status }) => status === 'running');
        if (closed || running === undefined) return;
        const stopped = await api.stopTurn(running.id);
        if (closed) return;
        if (!stopped.ok) return tell(stopped.message);
        receive(stopped.value);
    }

    /** The server's answer about a change: shown in its turn and on the calendar, once. */
    function answered(changes: readonly Change[]) {
        set({ turns: changes.reduce(withChange, state.turns) });
        reach(changes.map((change) => ({ kind: 'change', change })));
    }

    async function decide(change: Change, ask: () => Promise<Outcome<Change>>): Promise<void> {
        if (closed || answering.has(change.id)) return;
        answering.add(change.id);
        const replied = await ask();
        answering.delete(change.id);
        if (closed) return;
        if (!replied.ok) return tell(replied.message);
        answered([replied.value]);
    }

    async function undoAll(turn: Turn): Promise<void> {
        if (closed || answering.has(turn.id)) return;
        answering.add(turn.id);
        const replied = await api.undoTurn(turn.id);
        answering.delete(turn.id);
        if (closed) return;
        if (!replied.ok) return tell(replied.message);
        answered(replied.value.changes);
        if (replied.value.left > 0)
            tell(`${replied.value.left} could not be undone, because they were changed again since.`);
    }

    return {
        read: () => state,
        subscribe: (listener: () => void) => {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        /** Where a refusal is told to the person; returns how to stop listening. */
        onProblem: (listener: (message: string) => void) => {
            problems.add(listener);
            return () => void problems.delete(listener);
        },
        start,
        actions: {
            send,
            stop,
            retry,
            undo: (change: Change) => decide(change, () => api.undoChange(change.id)),
            undoAll,
            answer: (change: Change, remove: boolean) => decide(change, () => api.answerChange(change.id, remove)),
            newChat,
            openChat,
            deleteChat,
            setDraft: (draft: string) => {
                if (!closed) set({ draft });
            },
            setModel: (picked: Model) => {
                if (!closed) set({ picked });
            },
            open: () => {
                if (closed) return;
                set({ isOpen: true });
                void start();
            },
            close: () => {
                if (!closed) set({ isOpen: false });
            },
        },
        /** The person is gone: nothing more is sent, shown or kept. */
        end: () => {
            closed = true;
            [...watching.keys()].forEach(unwatch);
            state = EMPTY;
            for (const listener of listeners) listener();
            listeners.clear();
            problems.clear();
        },
        isEnded: () => closed,
    };
}

let current: { owner: string; store: AgentStore } | null = null;

/** The signed-in person changed or signed out: their agent sends, shows and keeps nothing more. */
export function closeAgent(): void {
    current?.store.end();
    current = null;
}

/** One agent per signed-in person, writing to that person's calendar store. */
export function agentOf(owner: string): AgentStore {
    if (current?.owner !== owner) {
        current?.store.end();
        current = { owner, store: createAgent({ calendar: storeOf(owner) }) };
    }
    return current.store;
}

const IDLE = createAgent({ calendar: { applyFromAgent: () => {} } });
IDLE.end();

export type Agent = AgentState & {
    canSend: boolean;
    model: Model | null;
    send: () => Promise<void>;
    stop: () => Promise<void>;
    retry: (turn: Turn) => Promise<void>;
    undo: (change: Change) => Promise<void>;
    undoAll: (turn: Turn) => Promise<void>;
    answer: (change: Change, remove: boolean) => Promise<void>;
    newChat: () => void;
    openChat: (id: string) => Promise<void>;
    deleteChat: (id: string) => Promise<void>;
    setDraft: (text: string) => void;
    setModel: (model: Model) => void;
    open: () => void;
    close: () => void;
};

export function useAgent(): Agent {
    const { props } = usePage<SharedProps>();
    const toast = useToast();
    const owner = props.user?.id ?? null;
    const store = owner === null ? IDLE : agentOf(owner);
    const state = useSyncExternalStore(store.subscribe, store.read, () => EMPTY);
    const ready = props.agent?.ready === true;

    useEffect(() => store.onProblem((message) => toast.show({ message })), [store, toast]);
    useEffect(() => {
        if (ready) void store.start();
    }, [store, ready]);

    return {
        ...state,
        ...store.actions,
        canSend: ready && canSendFrom(state),
        model: state.picked ?? state.chat?.model ?? props.agent?.model ?? null,
    };
}
