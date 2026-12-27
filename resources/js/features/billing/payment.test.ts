import { describe, expect, it } from 'vitest';
import type { PlanInfo } from '@/types';
import { dollars } from './format';
import { afterCancel, arrived } from './payment';

const pro: PlanInfo = {
    plan: 'pro',
    paymentsOpen: true,
    renewsAt: null,
    endsAt: null,
    paymentFailed: false,
    allowance: null,
    creditMicros: 5_000_000,
    heldMicros: 0,
    leftMicros: 5_000_000,
    hasCustomer: true,
    purchases: [{ id: 'old', micros: 5_000_000, refundedMicros: 0, boughtAt: '2026-12-01T00:00:00Z' }],
};

describe('back from the payment page', () => {
    it('does not call credits confirmed until the new purchase is listed, although the person is on Pro already', () => {
        const intent = { owner: 'me', kind: 'credits', seen: ['old'] } as const;
        const bought = { id: 'new', micros: 10_000_000, refundedMicros: 0, boughtAt: '2026-12-27T00:00:00Z' };

        expect(arrived(pro, { ...intent, seen: [...intent.seen] })).toBe(false);
        expect(arrived({ ...pro, purchases: [bought, ...pro.purchases] }, { ...intent, seen: ['old'] })).toBe(true);
    });

    it('waits for the plan itself after an upgrade', () => {
        expect(arrived({ ...pro, plan: 'basic' }, { owner: 'me', kind: 'upgrade', seen: [] })).toBe(false);
    });

    it('says that nothing was bought only when it is known what was asked for and that it did not arrive', () => {
        const intent = { owner: 'me', kind: 'credits', seen: ['old'] } as const;

        expect(afterCancel(pro, { ...intent, seen: ['old'] })).toBe('nothing');
        expect(afterCancel(pro, { ...intent, seen: [] })).toBe('confirmed');
        expect(afterCancel(pro, null)).toBe('unknown');
    });
});

describe('money left', () => {
    it('is never rounded up to more than there is', () => {
        expect(dollars(2_999_999)).toBe('US$2.99');
        expect(dollars(1)).toBe('less than US$0.01');
    });
});
