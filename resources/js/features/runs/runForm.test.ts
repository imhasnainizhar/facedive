import { describe, expect, it, vi } from 'vitest';
import { OFFLINE } from './api';
import type { NewPlan, Outcome, RunsApi } from './api';
import { actionKey, changesOf, emptyValues, savePlan } from './runForm';
import type { RunValues } from './runForm';
import type { RunPlan } from '@/types';

const NOW = Date.parse('2026-12-26T10:00:00Z');
const ZONE = 'UTC';
const PLAN: RunPlan = {
    id: 'p1',
    title: 'Morning brief',
    instructions: 'Summarise the news',
    power: 'claude',
    model: 'claude-sonnet',
    routineId: null,
    spendLimitCents: 200,
    firstOn: '2026-12-28',
    startMinute: 540,
    repeats: 'weekly',
    nextAt: '2026-12-28T09:00:00Z',
};

function filled(over: Partial<RunValues>): RunValues {
    return {
        ...emptyValues({ date: '2026-12-28', minute: 540 }, 'claude'),
        title: 'Morning brief',
        instructions: 'Summarise the news',
        model: 'claude-sonnet',
        ...over,
    };
}

function fakeApi() {
    const created: NewPlan[] = [];
    const edited: unknown[] = [];
    const api: Pick<RunsApi, 'createPlan' | 'editPlan'> = {
        createPlan: vi.fn((plan: NewPlan): Promise<Outcome<RunPlan>> => {
            created.push(plan);
            return Promise.resolve({ ok: true, value: PLAN });
        }),
        editPlan: vi.fn((_id: string, changes: unknown): Promise<Outcome<RunPlan>> => {
            edited.push(changes);
            return Promise.resolve({ ok: true, value: PLAN });
        }),
    };
    return { api, created, edited };
}

describe('what a new run sends for each power', () => {
    it('sends a model and a limit in cents for Claude, and no routine', async () => {
        const { api, created } = fakeApi();
        await savePlan(api, { mode: 'create' }, filled({ spendDollars: '2.5' }), 'k1', { now: NOW, timeZone: ZONE });

        expect(created).toEqual([
            {
                key: 'k1',
                title: 'Morning brief',
                instructions: 'Summarise the news',
                firstOn: '2026-12-28',
                startMinute: 540,
                repeats: 'never',
                power: 'claude',
                model: 'claude-sonnet',
                spendLimitCents: 250,
            },
        ]);
    });

    it('sends a routine and no model or limit for the Claude app, even when a model was typed before', async () => {
        const { api, created } = fakeApi();
        const values = filled({ power: 'claude_app', routineId: 'r1', model: 'left-over' });
        await savePlan(api, { mode: 'create' }, values, 'k1', { now: NOW, timeZone: ZONE });

        expect(created[0]).toMatchObject({ power: 'claude_app', routineId: 'r1' });
        expect(created[0]).not.toHaveProperty('model');
        expect(created[0]).not.toHaveProperty('spendLimitCents');
    });

    it('clears the model and limit when an edit moves a run to the Claude app', () => {
        expect(changesOf(PLAN, filled({ power: 'claude_app', routineId: 'r1', repeats: 'weekly' }))).toEqual({
            power: 'claude_app',
            routineId: 'r1',
            model: null,
            spendLimitCents: null,
        });
    });
});

describe('a save that must not go out', () => {
    it('refuses a start that has passed, without calling the server', async () => {
        const { api } = fakeApi();
        const result = await savePlan(api, { mode: 'create' }, filled({ date: '2026-12-26', startMinute: 540 }), 'k', {
            now: NOW,
            timeZone: ZONE,
        });

        expect(result).toMatchObject({ kind: 'invalid', errors: { time: expect.any(String) } });
        expect(api.createPlan).not.toHaveBeenCalled();
    });

    it('leaves an old repeating run alone when its first day was not touched', async () => {
        const { api } = fakeApi();
        const old = { ...PLAN, firstOn: '2026-11-02' };
        const result = await savePlan(
            api,
            { mode: 'edit', plan: old },
            { ...filled({ repeats: 'weekly' }), date: '2026-11-02', title: 'New' },
            'k',
            {
                now: NOW,
                timeZone: ZONE,
            },
        );

        expect(result.kind).toBe('sent');
        expect(api.editPlan).toHaveBeenCalledWith('p1', { title: 'New' });
    });
});

describe('the key of a save', () => {
    it('stays the same over a retry after a lost connection and changes once the save went through', async () => {
        const failing: Pick<RunsApi, 'createPlan' | 'editPlan'> = {
            createPlan: vi.fn(() =>
                Promise.resolve<Outcome<RunPlan>>({ ok: false, message: 'offline', code: OFFLINE }),
            ),
            editPlan: vi.fn(),
        };
        let made = 0;
        const key = actionKey(() => `key-${++made}`);
        const target = { mode: 'create' } as const;

        await savePlan(failing, target, filled({}), key.current(), { now: NOW, timeZone: ZONE });
        await savePlan(failing, target, filled({}), key.current(), { now: NOW, timeZone: ZONE });
        const sent = vi.mocked(failing.createPlan).mock.calls.map(([plan]) => plan.key);
        expect(sent).toEqual(['key-1', 'key-1']);

        key.spent();
        expect(key.current()).toBe('key-2');
    });
});
