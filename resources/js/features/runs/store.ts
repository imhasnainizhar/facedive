// The runs for the days on screen, kept fresh by polling (docs/architecture/runs.md, "The calendar polls"), and which
// run or new plan the side panel shows. One store for the page; the calendar says which days it shows.

import { useEffect, useSyncExternalStore } from 'react';
import { runsApi } from './api';
import type { Listed, RunsApi } from './api';
import { forgetForms } from './runForm';
import { endSession } from './session';
import { isLive, runKey } from './state';
import type { Reported, Run } from '@/types';

/** While a run is live or a planned one is due: a running run changes on screen within 10 seconds (BH-RUN-19). */
export const LIVE_POLL_MS = 5_000;
/** The longest wait between two polls of a quiet page. */
export const QUIET_POLL_MS = 60_000;

export type Days = { from: string; to: string };
export type NewRun = { date: string; minute: number };

type State = {
    runs: readonly Run[];
    reported: readonly Reported[];
    open: Run | null;
    fresh: NewRun | null;
    /** Goes up when a run's stored detail changed without its state doing so. */
    revision: number;
};

const EMPTY: State = { runs: [], reported: [], open: null, fresh: null, revision: 0 };

const sameRun = (a: Run, b: Run) => runKey(a) === runKey(b);

function unchanged(a: readonly Run[], b: readonly Run[]): boolean {
    return a.length === b.length && a.every((run, index) => JSON.stringify(run) === JSON.stringify(b[index]));
}

export type RunsStore = ReturnType<typeof createRunsStore>;

export function createRunsStore({
    api = runsApi,
    visible = () => typeof document === 'undefined' || document.visibilityState !== 'hidden',
    reload = () => window.location.reload(),
}: { api?: Pick<RunsApi, 'listRuns'>; visible?: () => boolean; reload?: () => void } = {}) {
    let state = EMPTY;
    let owner: string | null = null;
    let days: Days | null = null;
    let timer: ReturnType<typeof setTimeout> | null = null;
    let asked = 0;
    let applied = 0;
    let ended = false;
    const listeners = new Set<() => void>();

    function set(next: Partial<State>) {
        state = { ...state, ...next };
        for (const listener of listeners) listener();
    }

    function stopTimer() {
        if (timer !== null) clearTimeout(timer);
        timer = null;
    }

    /** How long to wait for the next poll: 5 seconds while something is live or due, else until the next start. */
    function wait(): number {
        const now = Date.now();
        let next = QUIET_POLL_MS;
        for (const run of state.runs) {
            if (isLive(run.state)) return LIVE_POLL_MS;
            if (run.state !== 'planned') continue;
            const start = Date.parse(run.startsAt);
            if (start <= now) return LIVE_POLL_MS;
            next = Math.min(next, start - now);
        }
        return next;
    }

    function plan() {
        stopTimer();
        if (days === null || !visible()) return;
        timer = setTimeout(() => void load(), wait());
    }

    function receive({ value: runs, reported = [] }: Extract<Listed, { ok: true }>) {
        if (JSON.stringify(state.reported) !== JSON.stringify(reported)) set({ reported });
        const found =
            state.open === null ? undefined : runs.find((run) => state.open !== null && sameRun(run, state.open));
        const open = found ?? state.open;
        if (unchanged(state.runs, runs)) {
            if (open !== state.open) set({ open });
            return;
        }
        set({ runs, open });
    }

    async function load(): Promise<void> {
        const wanted = days;
        if (wanted === null) return;
        stopTimer();
        const mine = ++asked;
        const result = await api.listRuns(wanted.from, wanted.to);
        if (!result.ok && days === wanted && (result.status === 401 || result.status === 419)) {
            // The session ended elsewhere: every poll would say so again.
            if (!ended) {
                ended = true;
                clear();
                reload();
            }
            return;
        }
        // An older reply never overwrites a newer one, and a reply for days no longer shown is not for this page.
        if (result.ok && days === wanted && mine > applied) {
            applied = mine;
            receive(result);
        }
        // A failed poll keeps what is shown and tries again; only the newest request sets the next poll.
        if (mine === asked) plan();
    }

    function clear() {
        owner = null;
        reset();
    }

    function reset() {
        stopTimer();
        days = null;
        asked += 1;
        state = EMPTY;
        for (const listener of listeners) listener();
    }

    return {
        read: () => state,
        subscribe: (listener: () => void) => {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        ownerOf: () => owner,
        /** The calendar shows these days for this person: load them now and keep them fresh. */
        watch(person: string, shown: Days) {
            if (owner !== person) {
                owner = person;
                reset();
            }
            days = days !== null && days.from === shown.from && days.to === shown.to ? days : shown;
            void load();
        },
        /** The calendar is gone: poll no more. What was loaded stays for the next look. */
        unwatch() {
            days = null;
            asked += 1;
            stopTimer();
        },
        /** Something changed that the person did: ask now instead of at the next poll. */
        refresh: (): Promise<void> => load(),
        /** The tab was hidden or shown: a hidden one polls no more, a shown one asks at once. */
        visibilityChanged() {
            if (days === null) return;
            if (visible()) void load();
            else stopTimer();
        },
        detailsChanged: () => set({ revision: state.revision + 1 }),
        open: (run: Run) => set({ open: run, fresh: null }),
        newAt: (date: string, minute: number) => set({ fresh: { date, minute }, open: null }),
        close: () => set({ open: null, fresh: null }),
        clear: () => {
            ended = false;
            clear();
        },
    };
}

const store = createRunsStore();

if (typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', () => store.visibilityChanged());
}

const none: readonly Run[] = EMPTY.runs;
const nothingReported: readonly Reported[] = EMPTY.reported;

export function useRuns(): readonly Run[] {
    return useSyncExternalStore(
        store.subscribe,
        () => store.read().runs,
        () => none,
    );
}

/** For the calendar: shows `days` for `owner` (null: none, runs are not offered) and returns their runs. */
export function useRunDays(owner: string, days: Days | null): readonly Run[] {
    const from = days?.from;
    const to = days?.to;
    useEffect(() => {
        if (from === undefined || to === undefined) return;
        store.watch(owner, { from, to });
        return () => store.unwatch();
    }, [owner, from, to]);
    const runs = useRuns();
    return store.ownerOf() === owner ? runs : none;
}

/** What the person's apps reported for the days `useRunDays` shows. */
export function useReported(owner: string): readonly Reported[] {
    const reported = useSyncExternalStore(
        store.subscribe,
        () => store.read().reported,
        () => nothingReported,
    );
    return store.ownerOf() === owner ? reported : nothingReported;
}

export const refreshRuns = (): Promise<void> => store.refresh();
/** An open run reads its detail again: a disconnected app leaves a handed-over run in the same state. */
export const reloadRunDetail = (): void => store.detailsChanged();
/** Open a run in the side panel; a coming slot (`id` null) opens its plan. */
export const openRun = (run: Run): void => store.open(run);
/** Close whatever the run panel shows: the open run or the form for a new one. */
export const closeRun = (): void => store.close();
export const newRunAt = (date: string, minute: number): void => store.newAt(date, minute);
/** The signed-in person is gone: nothing of theirs stays, typed text included, and no reply of theirs counts. */
export const closeRuns = (): void => {
    endSession();
    forgetForms();
    store.clear();
};

/** The run or plan open in the side panel, as the latest poll has it; null when none. */
export function useOpenRun(): Run | null {
    return useSyncExternalStore(
        store.subscribe,
        () => store.read().open,
        () => null,
    );
}

export function useRunRevision(): number {
    return useSyncExternalStore(
        store.subscribe,
        () => store.read().revision,
        () => 0,
    );
}

/** Where the form for a new run opens; null when it is closed. */
export function useNewRun(): NewRun | null {
    return useSyncExternalStore(
        store.subscribe,
        () => store.read().fresh,
        () => null,
    );
}
