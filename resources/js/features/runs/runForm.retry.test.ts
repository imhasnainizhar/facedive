import { describe, expect, it, vi } from 'vitest';
import type { NewPlan, Outcome, RunsApi } from './api';
import { emptyValues, savePlan } from './runForm';
import type { RunPlan } from '@/types';

const PLAN: RunPlan = {
    id: 'p1',
    title: 'Brief',
    instructions: 'Summarise',
    power: 'claude',
    model: 'claude-sonnet',
    routineId: null,
    spendLimitCents: 200,
    firstOn: '2026-12-28',
    startMinute: 540,
    repeats: 'never',
    nextAt: '2026-12-28T09:00:00Z',
};
// The plan is for 09:00; this is 09:00:05, after the first try's reply was lost.
const AFTER_START = Date.parse('2026-12-28T09:00:05Z');
const values = {
    ...emptyValues({ date: '2026-12-28', minute: 540 }, 'claude'),
    title: 'Brief',
    instructions: 'Summarise',
    model: 'claude-sonnet',
};

function api() {
    const createPlan = vi.fn((_plan: NewPlan): Promise<Outcome<RunPlan>> => Promise.resolve({ ok: true, value: PLAN }));
    return { createPlan, editPlan: vi.fn<RunsApi['editPlan']>() };
}

describe('sending a save again after its reply was lost (m3-review 9)', () => {
    it('sends it although its start has passed meanwhile, and a fresh save is still refused', async () => {
        const server = api();
        const fresh = await savePlan(server, { mode: 'create' }, values, 'k1', { now: AFTER_START, timeZone: 'UTC' });
        expect(fresh).toMatchObject({ kind: 'invalid', errors: { time: 'Pick a time that has not passed.' } });
        expect(server.createPlan).not.toHaveBeenCalled();

        const again = await savePlan(server, { mode: 'create' }, values, 'k1', {
            now: AFTER_START,
            timeZone: 'UTC',
            retry: true,
        });
        expect(again.kind).toBe('sent');
        expect(server.createPlan).toHaveBeenCalledTimes(1);
    });
});
