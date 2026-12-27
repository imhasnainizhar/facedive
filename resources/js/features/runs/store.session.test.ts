import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Failure, Outcome } from './api';
import { actionKey, emptyValues, keepForm, peekForm } from './runForm';
import { sessionNow } from './session';
import { closeRuns, createRunsStore, LIVE_POLL_MS, QUIET_POLL_MS } from './store';
import type { Run } from '@/types';

const DAYS = { from: '2026-12-28', to: '2027-01-03' };
const running: Run = {
    id: 'r1',
    planId: 'p1',
    slotOn: null,
    startsAt: '2026-12-29T08:00:00Z',
    title: 'Brief',
    power: 'claude',
    state: 'running',
    stopping: false,
    reason: null,
};
const ended = (status: number): Failure => ({ ok: false, message: 'Unauthenticated.', code: null, status });

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe('a session that ended in another tab (m3-review 11)', () => {
    it.each([401, 419])('stops asking, clears what is shown and reloads the page once on a %i', async (status) => {
        const answers: Outcome<Run[]>[] = [{ ok: true, value: [running] }, ended(status), ended(status)];
        const listRuns = vi.fn(() => Promise.resolve(answers.shift() ?? ended(status)));
        const reload = vi.fn();
        const store = createRunsStore({ api: { listRuns }, reload });

        store.watch('ada', DAYS);
        await vi.advanceTimersByTimeAsync(0);
        expect(store.read().runs).toHaveLength(1);

        await vi.advanceTimersByTimeAsync(LIVE_POLL_MS);
        expect(reload).toHaveBeenCalledTimes(1);
        expect(store.read().runs).toEqual([]);
        expect(store.ownerOf()).toBeNull();

        const asked = listRuns.mock.calls.length;
        await vi.advanceTimersByTimeAsync(QUIET_POLL_MS * 3);
        expect(listRuns.mock.calls.length).toBe(asked);
        expect(reload).toHaveBeenCalledTimes(1);
    });
});

describe('what was typed when the session ends (m3-review 7)', () => {
    const target = { mode: 'create' } as const;
    const form = () => ({ values: emptyValues({ date: '2026-12-29', minute: 540 }, 'claude'), key: actionKey() });

    it('is forgotten, so the next person does not see it', () => {
        keepForm(target, form(), sessionNow());
        expect(peekForm(target)).toBeDefined();

        closeRuns();

        expect(peekForm(target)).toBeUndefined();
    });

    it('is not kept from a reply that was asked for in an earlier session', () => {
        const asked = sessionNow();
        closeRuns();

        keepForm(target, form(), asked);

        expect(peekForm(target)).toBeUndefined();
    });
});
