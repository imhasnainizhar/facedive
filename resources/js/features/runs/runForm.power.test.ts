import { describe, expect, it, vi } from 'vitest';
import type { RunsApi } from './api';
import { chosenPower, emptyValues, savePlan } from './runForm';

describe('a power that is not ready', () => {
    it('is not chosen for a new run, so no plan is sent', async () => {
        const runs = { powers: [{ id: 'claude' as const, ready: false }], routines: [] };
        const api: Pick<RunsApi, 'createPlan' | 'editPlan'> = { createPlan: vi.fn(), editPlan: vi.fn() };
        const values = {
            ...emptyValues({ date: '2026-12-28', minute: 540 }, 'claude'),
            title: 'Morning brief',
            instructions: 'Summarise the news',
            model: 'claude-sonnet',
        };

        const chosen = chosenPower(values.power, runs, { mode: 'create' });
        const result = await savePlan(api, { mode: 'create' }, values, 'k1', {
            now: Date.parse('2026-12-26T10:00:00Z'),
            timeZone: 'UTC',
            unchosen: chosen === null,
        });

        expect(chosen).toBeNull();
        expect(result).toMatchObject({ kind: 'invalid', errors: { power: expect.any(String) } });
        expect(api.createPlan).not.toHaveBeenCalled();
    });
});
