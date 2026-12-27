import { afterEach, describe, expect, it } from 'vitest';
import { GONE, OFFLINE } from './api';
import type { Outcome } from './api';
import { actionKey, emptyValues, forgetForms, keepForm, peekForm, settleKept } from './runForm';
import type { Target } from './runForm';
import { sessionNow } from './session';
import type { RunPlan } from '@/types';

const NEW: Target = { mode: 'create' };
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

function keep() {
    const values = { ...emptyValues({ date: '2026-12-28', minute: 540 }, 'claude'), title: 'Brief' };
    keepForm(NEW, { values, key: actionKey(() => 'k1') }, sessionNow());
}
const answering = (outcomes: Record<string, Outcome<RunPlan>>) => ({
    planOfKey: (key: string): Promise<Outcome<RunPlan>> =>
        Promise.resolve(outcomes[key] ?? { ok: false, message: 'Gone', code: GONE }),
});

afterEach(forgetForms);

describe('a new run that was left while its save was in doubt (m3-rereview 6)', () => {
    it('opens empty when the save was stored, so the next run is not typed over that plan', async () => {
        keep();
        expect(await settleKept(answering({ k1: { ok: true, value: PLAN } }))).toEqual({ ok: true, value: PLAN });
        expect(peekForm(NEW)).toBeUndefined();
    });

    it('comes back as typed when nothing was stored, and stays kept while nobody can say', async () => {
        keep();
        expect(await settleKept(answering({}))).toEqual({ ok: true, value: null });
        expect(peekForm(NEW)?.values.title).toBe('Brief');

        const offline = await settleKept(answering({ k1: { ok: false, message: 'Offline', code: OFFLINE } }));
        expect(offline.ok).toBe(false);
        expect(peekForm(NEW)?.values.title).toBe('Brief');
    });
});
