import { describe, expect, it } from 'vitest';
import { runRows } from './groups';
import { buildWeek } from './placement';
import type { Event, Run } from '@/types';

const run = (over: Partial<Run> = {}): Run => ({
    id: 'r1',
    planId: 'p1',
    slotOn: null,
    startsAt: '2026-12-29T09:00:00Z',
    title: 'Morning digest',
    power: 'claude',
    state: 'running',
    stopping: false,
    reason: null,
    ...over,
});
const meeting: Event = {
    id: 'e1',
    title: 'Standup',
    startsAt: '2026-12-29T09:00:00Z',
    endsAt: '2026-12-29T10:00:00Z',
    source: 'own',
    allDay: false,
    editable: true,
    readOnlyWhy: null,
    link: null,
};

describe('a run on the week', () => {
    it('sits beside an event that starts with it and is drawn 30 minutes tall', () => {
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'UTC',
            tasks: [],
            events: [meeting],
            runs: [run()],
        });
        const placed = days.find((day) => day.date === '2026-12-29')?.placed ?? [];

        expect(placed.map((item) => [item.kind, item.lane, item.lanes])).toEqual(
            expect.arrayContaining([
                ['event', expect.any(Number), 2],
                ['run', expect.any(Number), 2],
            ]),
        );
        expect(new Set(placed.map((item) => item.lane))).toEqual(new Set([0, 1]));
        const drawn = placed.find((item) => item.kind === 'run');
        expect(drawn && drawn.endMinute - drawn.startMinute).toBe(30);
        expect(drawn?.kindName).toBe('Agent run, Running, Claude');
    });

    it("is placed on the day it starts in the person's own zone", () => {
        // 23:30 in London on the 29th is 12:30 on the 30th in Auckland.
        const late = run({ startsAt: '2026-12-29T23:30:00Z' });
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'Pacific/Auckland',
            tasks: [],
            events: [],
            runs: [late],
        });
        const where = days.filter((day) => day.placed.length > 0).map((day) => [day.date, day.placed[0]?.startMinute]);
        expect(where).toEqual([['2026-12-30', 12 * 60 + 30]]);
    });

    it('is left out of the list when it starts outside the days shown', () => {
        const rows = runRows([run({ startsAt: '2027-01-12T09:00:00Z' })], ['2026-12-28', '2026-12-29'], 'UTC');
        expect(rows).toEqual([]);
    });
});
