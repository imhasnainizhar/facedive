import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Outcome } from './api';
import { createRunsStore, LIVE_POLL_MS, QUIET_POLL_MS } from './store';
import type { Run } from '@/types';

const NOW = Date.parse('2026-12-29T09:00:00Z');
const DAYS = { from: '2026-12-28', to: '2027-01-03' };

const run = (over: Partial<Run> & Pick<Run, 'planId'>): Run => ({
    id: over.planId,
    slotOn: null,
    startsAt: '2026-12-29T08:00:00Z',
    title: over.planId,
    power: 'claude',
    state: 'done',
    stopping: false,
    reason: null,
    ...over,
});
const at = (offsetMs: number) => new Date(NOW + offsetMs).toISOString();
const ok = (runs: Run[]): Outcome<Run[]> => ({ ok: true, value: runs });
const LOST: Outcome<Run[]> = { ok: false, message: 'Could not reach the server.', code: null };

/** A server that answers each ask when the test says so. */
function setup(answers: Outcome<Run[]>[] = []) {
    const waiting: ((outcome: Outcome<Run[]>) => void)[] = [];
    let visible = true;
    const asked: string[] = [];
    const api = {
        listRuns: (from: string, to: string) => {
            asked.push(`${from}..${to}`);
            const next = answers.shift();
            if (next !== undefined) return Promise.resolve(next);
            return new Promise<Outcome<Run[]>>((resolve) => waiting.push(resolve));
        },
    };
    const store = createRunsStore({ api, visible: () => visible });
    return {
        store,
        asked,
        /** Answers the ask made `index`th among those still waiting; the first by default. */
        answer: (outcome: Outcome<Run[]>, index = 0) => waiting.splice(index, 1)[0]?.(outcome),
        hide: (hidden: boolean) => {
            visible = !hidden;
            store.visibilityChanged();
        },
    };
}

const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
});
afterEach(() => vi.useRealTimers());

describe('polling pace', () => {
    it('asks again every 5 seconds while a run is live', async () => {
        const server = setup([ok([run({ planId: 'a', state: 'running' })])]);
        server.store.watch('ada', DAYS);
        await settle();
        expect(server.asked).toHaveLength(1);

        await vi.advanceTimersByTimeAsync(LIVE_POLL_MS - 1);
        expect(server.asked).toHaveLength(1);
        await vi.advanceTimersByTimeAsync(1);
        expect(server.asked).toHaveLength(2);
    });

    it('asks every 5 seconds for a planned run whose time has come, until the server has started it', async () => {
        const server = setup([ok([run({ planId: 'a', state: 'planned', startsAt: at(-1000) })])]);
        server.store.watch('ada', DAYS);
        await settle();
        await vi.advanceTimersByTimeAsync(LIVE_POLL_MS);
        expect(server.asked).toHaveLength(2);
    });

    it('waits for the next planned start on screen when it is sooner than a minute', async () => {
        const server = setup([ok([run({ planId: 'a', state: 'planned', startsAt: at(20_000) })])]);
        server.store.watch('ada', DAYS);
        await settle();
        await vi.advanceTimersByTimeAsync(19_999);
        expect(server.asked).toHaveLength(1);
        await vi.advanceTimersByTimeAsync(1);
        expect(server.asked).toHaveLength(2);
    });

    it('asks after a minute when nothing is live and nothing starts sooner', async () => {
        const server = setup([ok([run({ planId: 'a', state: 'planned', startsAt: at(3_600_000) })])]);
        server.store.watch('ada', DAYS);
        await settle();
        await vi.advanceTimersByTimeAsync(QUIET_POLL_MS - 1);
        expect(server.asked).toHaveLength(1);
        await vi.advanceTimersByTimeAsync(1);
        expect(server.asked).toHaveLength(2);
    });

    it('asks no more once the calendar is gone', async () => {
        const server = setup([ok([run({ planId: 'a', state: 'running' })])]);
        server.store.watch('ada', DAYS);
        await settle();
        server.store.unwatch();
        await vi.advanceTimersByTimeAsync(QUIET_POLL_MS);
        expect(server.asked).toHaveLength(1);
    });
});

describe('a hidden tab', () => {
    it('asks nothing while hidden and asks at once when visible again', async () => {
        const server = setup([ok([run({ planId: 'a', state: 'running' })])]);
        server.store.watch('ada', DAYS);
        await settle();
        server.hide(true);

        await vi.advanceTimersByTimeAsync(QUIET_POLL_MS * 3);
        expect(server.asked).toHaveLength(1);

        server.hide(false);
        expect(server.asked).toHaveLength(2);
    });

    it('does not start polling again when the reply to an ask made before hiding arrives after', async () => {
        const server = setup();
        server.store.watch('ada', DAYS);
        await settle();
        server.hide(true);
        server.answer(ok([run({ planId: 'a', state: 'running' })]));
        await vi.advanceTimersByTimeAsync(QUIET_POLL_MS);
        expect(server.asked).toHaveLength(1);
    });
});

describe('replies', () => {
    it('never lets an older reply overwrite a newer one', async () => {
        const server = setup();
        server.store.watch('ada', DAYS);
        await settle();
        const refreshing = server.store.refresh();
        await settle();
        expect(server.asked).toHaveLength(2);

        // The second ask is answered first, with the run done; the first ask's late answer still says running.
        server.answer(ok([run({ planId: 'a', state: 'done' })]), 1);
        server.answer(ok([run({ planId: 'a', state: 'running' })]), 0);
        await refreshing;

        expect(server.store.read().runs.map((each) => each.state)).toEqual(['done']);
    });

    it('keeps what is shown when an ask fails and asks again', async () => {
        const server = setup([ok([run({ planId: 'a', state: 'running' })]), LOST]);
        server.store.watch('ada', DAYS);
        await settle();
        await vi.advanceTimersByTimeAsync(LIVE_POLL_MS);
        expect(server.asked).toHaveLength(2);
        expect(server.store.read().runs.map((each) => each.state)).toEqual(['running']);

        await vi.advanceTimersByTimeAsync(LIVE_POLL_MS);
        expect(server.asked).toHaveLength(3);
    });

    it('drops a reply for days that are no longer shown', async () => {
        const server = setup();
        server.store.watch('ada', DAYS);
        await settle();
        server.store.watch('ada', { from: '2027-01-04', to: '2027-01-10' });
        await settle();

        server.answer(ok([run({ planId: 'old' })]));
        server.answer(ok([run({ planId: 'new' })]));
        await settle();

        expect(server.store.read().runs.map((each) => each.planId)).toEqual(['new']);
    });

    it('keeps the open coming slot up to date when it becomes a run', async () => {
        const slot = run({ planId: 'p', id: null, slotOn: '2026-12-29', state: 'planned', startsAt: at(1000) });
        const server = setup([ok([slot]), ok([{ ...slot, id: 'r1', state: 'starting' }])]);
        server.store.watch('ada', DAYS);
        await settle();
        server.store.open(slot);
        await server.store.refresh();
        expect(server.store.read().open).toMatchObject({ id: 'r1', state: 'starting' });
    });
});
