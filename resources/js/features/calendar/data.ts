// The page's tasks and events: what it was loaded with, under the person's own changes. Calendar and List both read
// from here, so a change in one is in the other (BH-CAL-05).

import { useMemo, useState, useSyncExternalStore } from 'react';
import { fetchDone } from './api';
import type { Outcome } from './api';
import { rowsWith, withFiles } from './changes';
import { listable } from './groups';
import type { ItemKind, ItemOf } from './kinds';
import { EMPTY, storeOf } from './store';
import type { Store, StoreState } from './store';
import { propsAskedAt } from './visits';
import type { CalendarProps, Limit, Task } from '@/types';

type Loaded = {
    props: CalendarProps;
    askedAt: number;
    /** Done tasks past the first page, and the cursor for the next (BH-TSK-18). */
    olderDone: readonly Task[];
    moreDone: string | null;
};

function loadedFrom(props: CalendarProps): Loaded {
    return { props, askedAt: propsAskedAt(), olderDone: [], moreDone: props.moreDone };
}

/**
 * Whether two props come from one load. Inertia keeps the old arrays when a reply holds equal ones, so only
 * `loadedAt` can tell that the server was asked again.
 */
export function sameLoad(a: CalendarProps, b: CalendarProps): boolean {
    return a.loadedAt === b.loadedAt;
}

export type CalendarData = Pick<
    Store,
    | 'create'
    | 'update'
    | 'remove'
    | 'restore'
    | 'isGone'
    | 'keepDraft'
    | 'dropDraft'
    | 'attach'
    | 'detach'
    | 'refreshEvents'
    | 'refreshTasks'
    | 'isSaving'
    | 'isClosed'
    | 'realId'
> & {
    tasks: readonly Task[];
    events: readonly ItemOf['event'][];
    /** The tasks for the list: all but the done ones whose page is not loaded yet. */
    listTasks: readonly Task[];
    limit: Limit | null;
    unsaved: StoreState['unsaved'];
    find: <K extends ItemKind>(kind: K, id: string) => ItemOf[K] | undefined;
    moreDone: boolean;
    loadMoreDone: () => Promise<Outcome>;
};

export function useCalendarData(props: CalendarProps, owner: string): CalendarData {
    const store = storeOf(owner);
    const state = useSyncExternalStore(store.subscribe, store.read, () => EMPTY);
    const [held, setLoaded] = useState(() => loadedFrom(props));

    let loaded = held;
    if (!sameLoad(held.props, props)) {
        loaded = loadedFrom(props);
        setLoaded(loaded);
    }

    const rows = useMemo(() => {
        const { props: given, askedAt, olderDone } = loaded;
        const items: { [K in ItemKind]: ReadonlyMap<string, ItemOf[K]> } = {
            task: withFiles(
                rowsWith({ rows: [...olderDone, ...given.listTasks, ...given.tasks], askedAt }, state.changes.task),
                state.files,
                { askedAt, known: state.changes.task.known },
            ),
            event: rowsWith({ rows: given.events, askedAt }, state.changes.event),
        };
        return items;
    }, [loaded, state.changes, state.files]);
    const tasks = useMemo(() => [...rows.task.values()], [rows.task]);
    const events = useMemo(() => [...rows.event.values()], [rows.event]);
    const listTasks = useMemo(
        () =>
            listable(tasks, {
                loaded: [...loaded.props.listTasks, ...loaded.olderDone],
                more: loaded.moreDone !== null,
            }),
        [tasks, loaded],
    );

    async function loadMoreDone(): Promise<Outcome> {
        const cursor = loaded.moreDone;
        if (cursor === null) return { ok: true, value: undefined };
        const page = await fetchDone(cursor);
        // Whatever the answer, it is not for whoever is in this tab now.
        if (store.isClosed()) return { ok: true, value: undefined };
        if (!page.ok) return page;
        const { tasks: older, moreDone } = page.value;
        setLoaded((now) =>
            now.moreDone === cursor ? { ...now, olderDone: [...now.olderDone, ...older], moreDone } : now,
        );
        return { ok: true, value: undefined };
    }

    return {
        ...store,
        tasks,
        events,
        listTasks,
        limit: state.limit !== null && state.limit.at > loaded.askedAt ? state.limit.value : props.limit,
        unsaved: state.unsaved,
        find: (kind, id) => rows[kind].get(store.realId(id)),
        moreDone: loaded.moreDone !== null,
        loadMoreDone,
    };
}
