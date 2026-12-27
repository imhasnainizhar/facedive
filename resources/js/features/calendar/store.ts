// The person's changes to tasks and events: shown at once, sent one at a time per item, settled by the answer. It
// lives above the page, so a change, its Undo and what a person typed outlast a move to another page.

import { GONE, googleVersion, itemApi } from './api';
import type { EventFields, Failure, FieldsOf, ItemApi, Outcome, PatchOf } from './api';
import { begin, isGone, learn, settle } from './changes';
import type { Change, FileChange, Overlay } from './changes';
import type { Draft } from './form';
import { KINDS } from './kinds';
import type { ItemKind, ItemOf } from './kinds';
import { tick as nextTick } from './visits';
import { connectionsApi } from '@/features/connections/api';
import type { ConnectionsApi, NewTaskFile } from '@/features/connections/api';
import type { Event, Limit, Task } from '@/types';

export type StoreState = {
    changes: { readonly [K in ItemKind]: Overlay<ItemOf[K]> };
    limit: { value: Limit; at: number } | null;
    /** Panels that were closed while saving and then refused, oldest first. */
    unsaved: readonly Draft[];
    files: readonly FileChange[];
};

export const EMPTY: StoreState = {
    changes: { task: { pending: [], known: new Map() }, event: { pending: [], known: new Map() } },
    limit: null,
    unsaved: [],
    files: [],
};

const OK: Outcome = { ok: true, value: undefined };
/** Not sent, because a change it was made on top of was refused. That refusal has already said why. */
export const NOT_SENT: Outcome = { ok: false, message: '', code: 'not_sent' };

/** A create can only find its item gone when an earlier try with the same key had made it. */
function deletedSince(failure: Failure): Failure {
    if (failure.code !== GONE) return failure;
    return { ...failure, message: 'This was added before and has been deleted since. Add it again to make a new one.' };
}

type Step<T> = { outcome: Outcome; row?: T | null };
type Body<T> = Change<T> extends infer C ? (C extends unknown ? Omit<C, 'seq' | 'id'> : never) : never;

export type Store = ReturnType<typeof createStore>;

export function createStore({
    api = itemApi,
    fileApi = connectionsApi,
    tick = nextTick,
}: { api?: ItemApi; fileApi?: ConnectionsApi; tick?: () => number } = {}) {
    let state = EMPTY;
    let closed = false;
    let seqs = 0;
    const listeners = new Set<() => void>();
    /** The last request per item. The next one waits for it, so the server sees changes in the order they were made. */
    const last = new Map<string, Promise<Outcome>>();
    /** Item requests with no answer yet, and the item each is for. */
    const unanswered = new Map<Promise<Outcome>, string>();
    /** The key a new item was sent with, to the id the server gave it. */
    const realIds = new Map<string, string>();

    const realId = (id: string) => realIds.get(id) ?? id;

    function set(next: Partial<StoreState>) {
        state = { ...state, ...next };
        for (const listener of listeners) listener();
    }

    function setChanges<K extends ItemKind>(kind: K, next: Overlay<ItemOf[K]>) {
        set({ changes: { ...state.changes, [kind]: next } });
    }

    function run<K extends ItemKind>(
        kind: K,
        given: string,
        body: Body<ItemOf[K]>,
        send: (id: string) => Promise<Step<ItemOf[K]>>,
    ): Promise<Outcome> {
        const id = realId(given);
        const seq = ++seqs;
        setChanges(kind, begin<ItemOf[K]>(state.changes[kind], { ...body, seq, id }));

        const request = (last.get(id) ?? Promise.resolve(OK)).then(async () => {
            if (closed) return OK;
            const { outcome, row } = await send(realId(id));
            if (row && row.id !== realId(id)) {
                realIds.set(id, row.id);
                const newest = last.get(id);
                if (newest !== undefined) last.set(row.id, newest);
            }
            setChanges(
                kind,
                settle<ItemOf[K]>(state.changes[kind], { seq, id: row ? id : realId(id), row, at: tick() }),
            );
            return closed ? OK : outcome;
        });
        last.set(id, request);
        unanswered.set(request, id);
        void request.then(() => unanswered.delete(request));
        return request;
    }

    function update<K extends ItemKind>(
        kind: K,
        id: string,
        patch: PatchOf[K],
        seen?: Partial<EventFields>,
        /** Made on the item as shown, unanswered changes and all, so it is not sent if one of those is refused. */
        asShown = false,
    ): Promise<Outcome> {
        if (Object.keys(patch).length === 0) return Promise.resolve(OK);
        const under = asShown ? [...unanswered].filter(([, of]) => realId(of) === realId(id)) : [];
        return run(kind, id, { type: 'patch', patch: KINDS[kind].form.drawnPatch(patch) }, async (real) => {
            const before = await Promise.all(under.map(([request]) => request));
            if (before.some((outcome) => !outcome.ok)) return { outcome: NOT_SENT };
            const saved = await api[kind].update(real, patch, seen);
            if (saved.ok) return { outcome: OK, row: saved.value.item };
            const theirs = googleVersion(saved);
            if (theirs !== null) applyFromAgent('event', theirs.id, theirs);
            return saved.code === GONE ? { outcome: saved, row: null } : { outcome: saved };
        });
    }

    function create<K extends ItemKind>(kind: K, key: string, fields: FieldsOf[K]): Promise<Outcome> {
        const { form } = KINDS[kind];
        return run(kind, key, { type: 'put', row: form.drawn(realId(key), fields) }, async () => {
            const made = await api[kind].create(key, fields);
            if (!made.ok) return { outcome: deletedSince(made) };
            const { item, limit } = made.value;
            if (limit !== null) set({ limit: { value: limit, at: tick() } });

            // An answer to a repeated key is the item as first stored; what was typed since still has to be saved.
            const missing = form.missing(item, fields);
            if (Object.keys(missing).length === 0) return { outcome: OK, row: item };
            const saved = await api[kind].update(item.id, missing);
            if (saved.ok) return { outcome: OK, row: saved.value.item };
            return { outcome: deletedSince(saved), row: saved.code === GONE ? null : item };
        });
    }

    function remove(kind: ItemKind, id: string): Promise<Outcome> {
        return run(kind, id, { type: 'drop' }, async (real) => {
            const removed = await api[kind].remove(real);
            return removed.ok || removed.code === GONE ? { outcome: OK, row: null } : { outcome: removed };
        });
    }

    function restore<K extends ItemKind>(kind: K, item: ItemOf[K]): Promise<Outcome> {
        const row = { ...item, id: realId(item.id) };
        return run(kind, item.id, { type: 'put', row }, async (real) => {
            const restored = await api[kind].restore(real);
            if (restored.ok) return { outcome: OK, row: restored.value.item };
            return restored.code === GONE ? { outcome: restored, row: null } : { outcome: restored };
        });
    }

    /**
     * The server says what an item is now, or that it is gone (row null), outside the answer to a save: shown at once,
     * under whatever the person has not saved.
     */
    function applyFromAgent<K extends ItemKind>(kind: K, id: string, row: ItemOf[K] | null): void {
        if (closed) return;
        setChanges(kind, learn<ItemOf[K]>(state.changes[kind], { id: realId(id), row, at: tick() }));
    }

    /** After the item's earlier changes, so a file is added to a task the server already has. */
    function fileRequest(given: string, send: (id: string) => Promise<Outcome>): Promise<Outcome> {
        const id = realId(given);
        const request = (last.get(id) ?? Promise.resolve(OK)).then(async () => {
            if (closed) return OK;
            const outcome = await send(realId(id));
            return closed ? OK : outcome;
        });
        last.set(id, request);
        return request;
    }

    const attach = (taskId: string, file: NewTaskFile) =>
        fileRequest(taskId, async (id) => {
            const added = await fileApi.attachFile(id, file);
            if (!added.ok) return added;
            set({ files: [...state.files, { taskId: id, at: tick(), added: added.value }] });
            return OK;
        });

    const detach = (taskId: string, fileId: string) =>
        fileRequest(taskId, async (id) => {
            const removed = await fileApi.detachFile(id, fileId);
            if (!removed.ok && removed.code !== GONE) return removed;
            set({ files: [...state.files, { taskId: id, at: tick(), removed: fileId }] });
            return OK;
        });

    /**
     * The rows the server held when it was asked at `askedAt`: `gone` of them are no longer there. What was settled
     * or typed since then stays on top.
     */
    function lookedAt<K extends ItemKind>(
        kind: K,
        rows: readonly ItemOf[K][],
        gone: readonly ItemOf[K][],
        askedAt: number,
    ): void {
        if (closed) return;
        const older = (id: string) => (state.changes[kind].known.get(id)?.at ?? 0) < askedAt;
        const busy = (id: string) => state.changes[kind].pending.some((change) => change.id === id);
        let next: Overlay<ItemOf[K]> = state.changes[kind];
        for (const row of rows) if (older(row.id)) next = learn(next, { id: row.id, row, at: askedAt });
        for (const { id } of gone) {
            if (older(id) && !busy(id)) next = learn<ItemOf[K]>(next, { id, row: null, at: askedAt });
        }
        setChanges(kind, next);
    }

    /** The events of the days from the instant `from` to `to`, as looked at. */
    function refreshEvents(
        rows: readonly Event[],
        shown: readonly Event[],
        { from, to, askedAt }: { from: number; to: number; askedAt: number },
    ): void {
        const found = new Set(rows.map((row) => row.id));
        const gone = shown.filter(
            (event) => !found.has(event.id) && Date.parse(event.startsAt) < to && Date.parse(event.endsAt) > from,
        );
        lookedAt('event', rows, gone, askedAt);
    }

    /**
     * Every task still to do and those of the days from `from` to `to`, as looked at. A done task of another day is
     * not all there, so its absence says nothing.
     */
    function refreshTasks(
        rows: readonly Task[],
        shown: readonly Task[],
        { from, to, askedAt }: { from: string; to: string; askedAt: number },
    ): void {
        const found = new Set(rows.map((row) => row.id));
        const gone = shown.filter(
            (task) =>
                !found.has(task.id) &&
                (task.status === 'todo' || (task.dueOn !== null && task.dueOn >= from && task.dueOn <= to)),
        );
        lookedAt('task', rows, gone, askedAt);
    }

    return {
        attach,
        detach,
        refreshEvents,
        refreshTasks,
        /** Whether a change, an Undo included, is still without its answer. */
        isSaving: () => state.changes.task.pending.length > 0 || state.changes.event.pending.length > 0,
        read: () => state,
        subscribe: (listener: () => void) => {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        realId,
        create,
        update,
        remove,
        restore,
        applyFromAgent,
        isGone: (kind: ItemKind, id: string) => isGone<ItemOf[ItemKind]>(state.changes[kind], realId(id)),
        /** Keeps what a person typed until they have seen it again. */
        keepDraft: (draft: Draft) => set({ unsaved: [...state.unsaved.filter(({ key }) => key !== draft.key), draft] }),
        dropDraft: (key: string) => set({ unsaved: state.unsaved.filter((draft) => draft.key !== key) }),
        /** The person is gone: what is still queued is not sent, and no outcome is reported to anyone else's page. */
        close: () => {
            closed = true;
        },
        isClosed: () => closed,
    };
}

let current: { owner: string; store: Store } | null = null;

/** The signed-in person changed or signed out: their store sends and reports nothing more. */
export function closeStore(): void {
    current?.store.close();
    current = null;
}

/** One store per signed-in person: the next person in this tab starts with an empty one. */
export function storeOf(owner: string): Store {
    if (current?.owner !== owner) {
        current?.store.close();
        current = { owner, store: createStore() };
    }
    return current.store;
}
