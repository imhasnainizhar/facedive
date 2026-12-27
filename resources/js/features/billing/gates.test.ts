import { describe, expect, it } from 'vitest';
import { isTurn } from '@/features/agent/api';
import { billingWall } from './access';
import { refundWords } from './format';

describe('a purchase that was given back', () => {
    it('says so, with the amount when it was only a part', () => {
        expect(refundWords(20_000_000, 0)).toBeNull();
        expect(refundWords(20_000_000, 10_000_000)).toBe('US$10.00 refunded');
        expect(refundWords(20_000_000, 20_000_000)).toBe('Refunded');
    });
});

describe('an answer cut because Pro ended', () => {
    // A notice the page does not know makes the whole chat unreadable.
    it('is read, and says that it needs Pro', () => {
        const turn = {
            id: 't1',
            chatId: 'c1',
            message: 'Plan my week',
            status: 'failed',
            activity: null,
            parts: [],
            notice: { code: 'needs_pro', message: 'This needs Pro' },
            draftWeek: null,
            createdAt: '2026-12-27T09:00:00Z',
        };

        expect(isTurn(turn)).toBe(true);
        expect(billingWall('needs_pro', 'turn')?.sentence).toBe('This needs Pro, so the answer stops here.');
    });
});
