// The agent as the page sees it: the chats, the open chat, the draft and what the agent changed. It lives above the
// page, so a move to another page, a closed panel or another week keeps the chat and what was typed. Changes the
// agent makes reach the calendar as they happen (BH-AGT-10, BH-CAL-05).

import { usePage } from '@inertiajs/react';
import { useEffect, useSyncExternalStore } from 'react';
import { useNeedsPro } from '../billing/access';
import { newKey } from '../calendar/form';
import type { ItemKind, ItemOf } from '../calendar/kinds';
import { storeOf } from '../calendar/store';
import { agentApi, GONE, mayBeStored, notDeleted, UNREADABLE } from './api';
import type { AgentApi, Failure, Outcome, Sent } from './api';
import { followTurn } from './live';
import type { Follow } from './live';
import { memoryApi } from '../memory/api';
import type { MemoryApi } from '../memory/api';
import { suggestionsApi } from '../suggestions/api';
import type { SuggestionsApi } from '../suggestions/api';
import { GENERIC } from '@/lib/http';
import type { Change, Chat, Model, Part, Remembered, SharedProps, Turn } from '@/types';

/** What the panel shows. Not the shared prop `AgentState` of types.ts, which only says whether the agent is ready. */
export type AgentView = {
    chats: readonly Chat[];
    chat: Chat | null;
    turns: readonly Turn[];
    draft: string;
    sending: boolean;
    /** The model the person chose for the next message; null leaves it to the chat's own. */
    picked: Model | null;
    isOpen: boolean;
    shrunk: boolean;
    unread: boolean;
    /** The answer of this person that runs, in whichever chat; null when none is known. */
    runningId: string | null;
    /** What the panel says above the message box when a send, retry, stop, chat or model action failed. */
    problem: string | null;
    /** The server's code for `problem`, for one the plan or the money explains. */
    problemCode: string | null;
    /** Change id to the server's sentence when Undo or an answer to a delete question was refused. */
    refused: Readonly<Record<string, string>>;
};

const EMPTY: AgentView = {
    chats: [],
    chat: null,
    turns: [],
    draft: '',
    sending: false,
    picked: null,
    isOpen: false,
    shrunk: false,
    unread: false,
    runningId: null,
    problem: null,
    problemCode: null,
    refused: {},
};

const SHOWN = { isOpen: true, shrunk: false, unread: false } as const;

export const isRunning = (turns: readonly Turn[]): boolean => turns.some((turn) => turn.status === 'running');

/** What tells that a draft may have written more suggestions, or a deleted chat taken some away. */
export function draftMark({ runningId, turns, chats }: AgentView): string {
    const activity = turns.find(({ id }) => id === runningId)?.activity ?? '';
    return `${runningId ?? ''} ${activity} ${chats.length}`;
}

/** True while any answer of this person runs, also when another chat is open (BR-AGT-20). */
export const isBusy = ({ runningId, turns }: AgentView): boolean => runningId !== null || isRunning(turns);

/** Only an applied or undone change moves an item; asked and kept leave it as it is. */
const MOVES_ITEM: readonly Change['state'][] = ['applied', 'undone'];

/** A change's state only goes forward: asked, then applied or kept; applied, then undone. */
const STEP: Record<Change['state'], number> = { asked: 0, applied: 1, kept: 1, undone: 2 };

/** A refusal the server gave about this change (409), as against a request that never got through. */
function isRefusal(failed: Failure): boolean {
    return failed.status === 409;
}

/** The answer of a turn the server no longer knows: it ended, as far as this tab can tell. */
const ENDED = 'stopped';

/** What a `problem` is about, so that it goes when that is no longer true. */
type About = 'busy' | 'loading' | null;

export function canSendFrom(view: AgentView): boolean {
    return view.draft.trim() !== '' && !view.sending && !isBusy(view);
}

/** The calendar's side of the agent: what the server says an item is now, or null once it is gone. */
export type Calendar = { applyFromAgent: (kind: ItemKind, id: string, row: ItemOf[ItemKind] | null) => void };

export type Options = {
    api?: AgentApi;
    calendar: Calendar;
    key?: () => string;
    follow?: (options: Follow) => () => void;
    memories?: Pick<MemoryApi, 'deleteMemory'>;
    week?: Pick<SuggestionsApi, 'draftWeek'>;
};

/** Up to three of the titles, and how many more there are. */
function named(titles: readonly string[]): string {
    const quoted = titles.slice(0, 3).map((title) => `“${title}”`);
    const more = titles.length - quoted.length;
    if (more > 0) return `${quoted.join(', ')} and ${more} more`;
    const last = quoted.pop() ?? '';
    return quoted.length === 0 ? last : `${quoted.join(', ')} and ${last}`;
}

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

export function createAgent({
    api = agentApi,
    calendar,
    key = newKey,
    follow = followTurn,
    memories = memoryApi,
    week = suggestionsApi,
}: Options) {
    let state = EMPTY;
    let closed = false;
    let views = 0;
    let starting: 'idle' | 'loading' | 'loaded' = 'idle';
    let touched = false;
    /** The key a message was sent with, until the server has answered it: a second press sends the same one. */
    let composed: { key: string; chatId: string | null; message: string } | null = null;
    /** The key a turn was retried with, until the server has answered it. */
    const retries = new Map<string, string>();
    /** The furthest state each change has reached here, so an older snapshot cannot take it back. */
    const furthest = new Map<string, Change>();
    /** The last snapshot of each turn that ended: a turn that ended does not run again. */
    const finished = new Map<string, Turn>();
    /** The state of a change when it was refused, so the sentence goes once the change has moved. */
    const refusedAt = new Map<string, Change['state']>();
    const listeners = new Set<() => void>();
    const watching = new Map<string, () => void>();
    /** Every (change, state) that has reached the calendar. */
    const reached = new Set<string>();
    const answering = new Set<string>();
    /** Memories deleted from here: an older snapshot of a turn cannot bring one back. */
    const forgotten = new Set<string>();
    let about: About = null;

    function set(next: Partial<AgentView>) {
        const wasBusy = isBusy(state);
        state = { ...state, ...next };
        if (about === 'busy' && wasBusy && !isBusy(state)) state = { ...state, problem: null };
        if (state.problem === null) {
            about = null;
            state = { ...state, problemCode: null };
        }
        const moved = Object.keys(state.refused).filter((id) => {
            const now = furthest.get(id)?.state;
            return now !== undefined && now !== refusedAt.get(id);
        });
        if (moved.length > 0) {
            state = {
                ...state,
                refused: Object.fromEntries(Object.entries(state.refused).filter(([id]) => !moved.includes(id))),
            };
        }
        for (const listener of listeners) listener();
    }

    function report(message: string, subject: About = null, code: string | null = null) {
        set({ problem: message, problemCode: code });
        about = subject;
    }

    /** What was wrong with loading is not true any more. */
    function loaded() {
        if (about === 'loading') set({ problem: null });
    }

    /** A later request got through, so a sentence about one that did not is not true any more. */
    function gotThrough() {
        if (state.problem !== null) set({ problem: null });
    }

    function refuse(change: Change, message: string) {
        refusedAt.set(change.id, furthest.get(change.id)?.state ?? change.state);
        set({ refused: { ...state.refused, [change.id]: message } });
    }

    function advance(change: Change): Change {
        const known = furthest.get(change.id);
        if (known !== undefined && change.state !== known.state && STEP[change.state] <= STEP[known.state])
            return known;
        furthest.set(change.id, change);
        return change;
    }

    /** A turn as it may be shown: nothing in it older than what is already known. */
    function accept(turn: Turn): Turn {
        const ended = finished.get(turn.id);
        const base = ended !== undefined && turn.status === 'running' ? ended : turn;
        if (base.status !== 'running') finished.set(base.id, base);
        return {
            ...base,
            parts: base.parts.map((part) => {
                if (part.kind === 'change') return { ...part, change: advance(part.change) };
                if (part.kind === 'memory' && forgotten.has(part.memory.id)) return gone(part);
                return part;
            }),
        };
    }

    function gone(part: Part & { kind: 'memory' }): Part {
        return { ...part, memory: { ...part.memory, forgotten: true } };
    }

    /** A memory was deleted, or all of them (null): the chat stops offering Forget for it. */
    function memoryGone(id: string | null): void {
        if (closed) return;
        if (id !== null) forgotten.add(id);
        const turns = state.turns.map((turn) => ({
            ...turn,
            parts: turn.parts.map((part) => {
                if (part.kind !== 'memory' || (id !== null && part.memory.id !== id)) return part;
                forgotten.add(part.memory.id);
                return gone(part);
            }),
        }));
        set({ turns });
    }

    async function unremember(memory: Remembered): Promise<void> {
        if (closed || answering.has(memory.id)) return;
        answering.add(memory.id);
        const replied = await memories.deleteMemory(memory.id);
        answering.delete(memory.id);
        if (closed) return;
        if (!replied.ok && replied.code !== GONE) return report(replied.message);
        gotThrough();
        memoryGone(memory.id);
    }

    /** What a turn says about the answer that runs. */
    function running(turn: Turn): Partial<AgentView> {
        if (turn.status === 'running') return { runningId: turn.id };
        return state.runningId === turn.id ? { runningId: null } : {};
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

    function receive(seen: Turn) {
        if (closed) return;
        const turn = accept(seen);
        if (state.shrunk && state.runningId === turn.id && turn.status !== 'running') set({ unread: true });
        set({ ...running(turn), ...(state.chat?.id === turn.chatId ? { turns: upsert(state.turns, turn) } : {}) });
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
                    if (!opened.ok) {
                        if (opened.code === GONE) forget(turn.id);
                        return opened;
                    }
                    const found = opened.value.turns.find(({ id }) => id === turn.id) ?? null;
                    // A turn this page cannot read still runs: it is read again, not given up.
                    if (found === null && opened.value.unreadable?.includes(turn.id) === true) {
                        return { ok: false, message: GENERIC, code: UNREADABLE };
                    }
                    if (found === null) forget(turn.id);
                    return { ok: true, value: found };
                },
                onTurn: (now) => {
                    if (now.status !== 'running') watching.delete(now.id);
                    receive(now);
                },
            }),
        );
    }

    /** A turn that is gone no longer runs, whatever was last seen of it: it leaves the screen as ended. */
    function forget(id: string) {
        watching.delete(id);
        const turns = state.turns.map((turn) => {
            if (turn.id !== id || turn.status !== 'running') return turn;
            const ended = { ...turn, status: ENDED, activity: null } satisfies Turn;
            finished.set(id, ended);
            return ended;
        });
        set({ turns, ...(state.runningId === id ? { runningId: null } : {}) });
    }

    function unwatch(id: string) {
        watching.get(id)?.();
        watching.delete(id);
    }

    function show(chat: Chat, opened: readonly Turn[]) {
        const turns = opened.map(accept);
        // The server holds the message that is still waiting to be sent again: the chat shows it, so it is not new.
        if (composed?.chatId === chat.id && turns.at(-1)?.message === composed.message) composed = null;
        const live = turns.find(({ status }) => status === 'running');
        const over = turns.some(({ id }) => id === state.runningId);
        set({
            chat,
            turns,
            picked: null,
            ...(live === undefined ? (over ? { runningId: null } : {}) : { runningId: live.id }),
        });
        turns.forEach(join);
    }

    async function start(): Promise<void> {
        if (closed || starting !== 'idle') return;
        starting = 'loading';
        const listed = await api.listChats();
        if (closed) return;
        if (!listed.ok) {
            starting = 'idle';
            return report(listed.message, 'loading');
        }
        loaded();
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
        if (!opened.ok) return report(opened.message, 'loading');
        gotThrough();
        show(opened.value.chat, opened.value.turns);
    }

    function newChat(): void {
        if (closed) return;
        touched = true;
        views += 1;
        gotThrough();
        set({ chat: null, turns: [], picked: null });
    }

    async function deleteChat(id: string): Promise<void> {
        if (closed) return;
        const gone = await api.deleteChat(id);
        if (closed) return;
        if (!gone.ok && gone.code !== GONE) return report(gone.message);
        gotThrough();
        for (const turn of state.turns) {
            if (turn.chatId !== id) continue;
            unwatch(turn.id);
            forget(turn.id);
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
            report(sent.message, sent.code === 'busy' ? 'busy' : null, sent.code);
            if (sent.code === 'busy') await learnRunning();
            return sent;
        }
        land(sent.value, view);
        return { ok: true, value: undefined };
    }

    /** A new turn the server started: shown, unless the person has moved to another chat since (`view`). */
    function land({ chat, turn: started }: Sent, view: number) {
        const turn = accept(started);
        set({ chats: [chat, ...state.chats.filter(({ id }) => id !== chat.id)], ...running(turn) });
        if (views === view) {
            const turns = state.chat?.id === chat.id ? upsert(state.turns, turn) : [turn];
            set({ chat, turns, picked: null });
        }
        join(turn);
        reach(turn.parts);
    }

    async function planWeek(weekStart: string): Promise<void> {
        if (closed) return;
        touched = true;
        set({ ...SHOWN, problem: null });
        void start();
        if (state.sending) return;
        const view = views;
        set({ sending: true });
        const sent = await week.draftWeek(weekStart);
        if (closed) return;
        set({ sending: false });
        if (sent.ok) return land(sent.value, view);
        report(sent.message, sent.code === 'busy' ? 'busy' : null, sent.code);
        if (sent.code === 'busy') await learnRunning();
    }

    /** Reads the open chat again: what was learned from it since appears then. */
    async function refresh(): Promise<void> {
        const id = state.chat?.id;
        if (id === undefined || state.sending || isBusy(state)) return;
        const view = views;
        const opened = await api.openChat(id);
        if (closed || !opened.ok || view !== views || state.sending || isBusy(state)) return;
        set({ turns: opened.value.turns.map(accept) });
    }

    /** The server says an answer runs that this tab never saw: find it, so that Stop reaches it. */
    async function learnRunning(): Promise<void> {
        if (isBusy(state)) return;
        const listed = await api.listChats();
        const latest = listed.ok ? listed.value[0] : undefined;
        if (closed || latest === undefined) return;
        const opened = await api.openChat(latest.id);
        if (closed || !opened.ok) return;
        const found = opened.value.turns.map(accept).find(({ status }) => status === 'running');
        if (found === undefined) return;
        set({ runningId: found.id });
        join(found);
    }

    async function send(): Promise<void> {
        if (closed || !canSendFrom(state)) return;
        const message = state.draft.trim();
        const chatId = state.chat?.id ?? null;
        touched = true;
        set({ problem: null });
        if (composed?.message !== message || composed.chatId !== chatId) composed = { key: key(), chatId, message };
        const sent = await submit(message, chatId, composed.key);
        if (closed) return;
        // Without a usable answer the message may have been stored, so its key stays for the next try.
        if (!sent.ok && mayBeStored(sent)) return;
        composed = null;
        if (sent.ok && state.draft.trim() === message) set({ draft: '' });
    }

    async function retry(turn: Turn): Promise<void> {
        if (closed || state.sending || isBusy(state)) return;
        // Sent as an ordinary message, a draft would write on the calendar.
        if (turn.draftWeek !== null) return planWeek(turn.draftWeek);
        set({ problem: null });
        const sentWith = retries.get(turn.id) ?? key();
        retries.set(turn.id, sentWith);
        const sent = await submit(turn.message, turn.chatId, sentWith);
        if (closed) return;
        if (sent.ok || !mayBeStored(sent)) retries.delete(turn.id);
    }

    async function stop(): Promise<void> {
        const id = state.runningId ?? state.turns.find(({ status }) => status === 'running')?.id;
        if (closed || id === undefined) return;
        const stopped = await api.stopTurn(id);
        if (closed) return;
        if (!stopped.ok) return report(stopped.message);
        gotThrough();
        receive(stopped.value);
    }

    /** The server's answer about a change: shown in its turn and on the calendar, once. */
    function answered(replies: readonly Change[]) {
        const changes = replies.map(advance);
        set({ turns: changes.reduce(withChange, state.turns) });
        reach(changes.map((change) => ({ kind: 'change', change })));
    }

    async function decide(change: Change, ask: () => Promise<Outcome<Change>>): Promise<void> {
        if (closed || answering.has(change.id)) return;
        answering.add(change.id);
        const replied = await ask();
        answering.delete(change.id);
        if (closed) return;
        if (!replied.ok) {
            if (!isRefusal(replied)) return report(replied.message);
            gotThrough();
            refuse(change, replied.message);
            // Answered the other way elsewhere: the card must show what it is now, not keep asking.
            if (replied.code === 'answered') await reread(change);
            return;
        }
        gotThrough();
        answered([replied.value]);
    }

    /** Reads the chat of a change again, when it is the one on screen. */
    async function reread(change: Change): Promise<void> {
        const holder = state.turns.find(({ parts }) =>
            parts.some((part) => part.kind === 'change' && part.change.id === change.id),
        );
        if (holder === undefined) return;
        const opened = await api.openChat(holder.chatId);
        if (closed || !opened.ok || state.chat?.id !== opened.value.chat.id) return;
        const turns = opened.value.turns.map(accept);
        set({ turns });
        const now = turns
            .flatMap(({ parts }) => parts)
            .find((part) => part.kind === 'change' && part.change.id === change.id);
        if (now !== undefined) reach([now]);
    }

    async function undoAll(turn: Turn): Promise<void> {
        if (closed || answering.has(turn.id)) return;
        answering.add(turn.id);
        const replied = await api.undoTurn(turn.id);
        answering.delete(turn.id);
        if (closed) return;
        if (!replied.ok) return report(replied.message);
        gotThrough();
        answered(replied.value.changes);
        const { left, leftTitles = [] } = replied.value;
        if (left > 0) {
            const which = leftTitles.length > 0 ? named(leftTitles) : String(left);
            const why = left === 1 ? 'it was changed since or is' : 'they were changed since or are';
            report(`${which} could not be undone, because ${why} older than 30 days.`);
        }
    }

    return {
        read: () => state,
        subscribe: (listener: () => void) => {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        start,
        actions: {
            send,
            stop,
            retry,
            undo: (change: Change) => decide(change, () => api.undoChange(change.id)),
            undoAll,
            answer: (change: Change, remove: boolean) =>
                decide(change, async () => notDeleted(await api.answerChange(change.id, remove), change, 'the agent')),
            newChat,
            openChat,
            deleteChat,
            planWeek,
            forget: unremember,
            memoryGone,
            /** Changes made outside the chat, by accepting suggestions or undoing that. */
            applied: (changes: readonly Change[]) => {
                if (!closed) answered(changes);
            },
            setDraft: (draft: string) => {
                if (!closed) set({ draft, problem: null });
            },
            setModel: (picked: Model) => {
                if (closed) return;
                gotThrough();
                set({ picked });
            },
            open: () => {
                if (closed) return;
                set(SHOWN);
                void (starting === 'loaded' ? refresh() : start());
            },
            /** Opens the panel for a person whose plan has no agent: the old chats are read, to read and delete. */
            show: () => {
                if (closed) return;
                set(SHOWN);
                void start();
            },
            /** Puts the agent away as a pill; what runs and what was typed stay. */
            shrink: () => {
                if (!closed) set({ shrunk: true });
            },
            close: () => {
                if (!closed) set({ isOpen: false, shrunk: false, unread: false });
            },
        },
        /** The person is gone: nothing more is sent, shown or kept. */
        end: () => {
            closed = true;
            [...watching.keys()].forEach(unwatch);
            state = EMPTY;
            for (const listener of listeners) listener();
            listeners.clear();
            [retries, furthest, finished, refusedAt, forgotten].forEach((each) => each.clear());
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

export type Agent = AgentView & { canSend: boolean; model: Model | null } & AgentStore['actions'];

export function useAgent(): Agent {
    const { props } = usePage<SharedProps>();
    const owner = props.user?.id ?? null;
    const store = owner === null ? IDLE : agentOf(owner);
    const state = useSyncExternalStore(store.subscribe, store.read, () => EMPTY);
    const needsPro = useNeedsPro();
    const ready = !needsPro && props.agent?.ready === true;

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
