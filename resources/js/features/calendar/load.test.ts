import { describe, expect, it } from 'vitest';
import { sameLoad } from './data';
import type { CalendarProps } from '@/types';

const first: CalendarProps = {
    loadedAt: '2026-12-29T09:00:00Z',
    weekStart: '2026-12-28',
    today: '2026-12-29',
    tasks: [],
    events: [],
    listTasks: [],
    moreDone: null,
    limit: null,
};

describe('a reload that holds the same lists as before', () => {
    it('is a new load, because Inertia hands back the old arrays when the new ones are equal', () => {
        // "Pay rent" was added elsewhere and deleted again: the reply's lists equal the first ones, and Inertia keeps
        // the old array objects. Only the server's `loadedAt` tells that the server was asked again.
        const reloaded = { ...first, loadedAt: '2026-12-29T09:05:00Z' };
        expect(reloaded.tasks).toBe(first.tasks);
        expect(sameLoad(first, reloaded)).toBe(false);
    });

    it('is the same load when only the week or the view was asked for, which leaves `loadedAt` as it was', () => {
        expect(sameLoad(first, { ...first, weekStart: '2027-01-04' })).toBe(true);
    });
});
