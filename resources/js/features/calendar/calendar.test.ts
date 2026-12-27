import { describe, expect, it } from 'vitest';
import { groupTasks } from './groups';
import { buildWeek, fitLanes } from './placement';
import type { Event, Task } from '@/types';

const task = (over: Partial<Task> & Pick<Task, 'id'>): Task => ({
    title: over.id,
    status: 'todo',
    dueOn: null,
    startMinute: null,
    durationMinutes: null,
    tag: null,
    doneAt: null,
    files: [],
    ...over,
});

const event = (over: Partial<Event> & Pick<Event, 'id' | 'startsAt' | 'endsAt'>): Event => ({
    title: over.id,
    source: 'own',
    allDay: false,
    editable: true,
    readOnlyWhy: null,
    link: null,
    ...over,
});

const column = (days: ReturnType<typeof buildWeek>, date: string) => days.find((day) => day.date === date);

describe('week placement', () => {
    it('puts two items at the same time in separate columns instead of covering each other', () => {
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'UTC',
            events: [],
            tasks: [
                task({ id: 'a', dueOn: '2026-12-29', startMinute: 540, durationMinutes: 60 }),
                task({ id: 'b', dueOn: '2026-12-29', startMinute: 540, durationMinutes: 60 }),
            ],
        });

        const placed = column(days, '2026-12-29')?.placed ?? [];
        expect(placed.map((item) => [item.id, item.lane, item.lanes])).toEqual([
            ['a', 0, 2],
            ['b', 1, 2],
        ]);
    });

    it('keeps every item of a crowded hour reachable when only two fit side by side', () => {
        const at = { dueOn: '2026-12-29', startMinute: 600, durationMinutes: 60 };
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'UTC',
            events: [],
            tasks: [
                // Done, so it gives its place to an open one.
                task({ id: 'a', ...at, status: 'done' }),
                ...['b', 'c', 'd', 'e', 'f'].map((id) => task({ id, ...at })),
                task({ id: 'alone', ...at, startMinute: 900 }),
            ],
        });

        const { shown, more } = fitLanes(column(days, '2026-12-29')?.placed ?? [], 2);
        expect(shown.map((item) => [item.id, item.lane, item.lanes, item.besideMore])).toEqual([
            ['b', 0, 2, true],
            ['c', 1, 2, true],
            ['alone', 0, 1, false],
        ]);
        expect(more.map(({ startMinute, items }) => [startMinute, items.map((item) => item.id)])).toEqual([
            [600, ['d', 'e', 'f', 'a']],
        ]);
    });

    it('moves the days an event fills to the all-day row, and keeps its short ends in the hours', () => {
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'UTC',
            events: [event({ id: 'trip', startsAt: '2026-12-29T09:00:00Z', endsAt: '2026-12-31T08:00:00Z' })],
            tasks: [
                task({ id: 'finished', dueOn: '2026-12-30', status: 'done' }),
                task({ id: 'open', dueOn: '2026-12-30' }),
                task({ id: 'timed', dueOn: '2026-12-30', startMinute: 600, durationMinutes: 60 }),
            ],
        });

        const allDay = days.map((day) => day.allDay.map((item) => [item.id, item.startMinute, item.endMinute]));
        const placed = days.map((day) => day.placed.map((item) => [item.id, item.lanes]));
        expect(allDay.slice(1, 4)).toEqual([
            [['trip', 540, 1440]],
            [
                ['trip', 0, 1440],
                ['open', 0, 1440],
                ['finished', 0, 1440],
            ],
            [],
        ]);
        expect(placed.slice(1, 4)).toEqual([[], [['timed', 1]], [['trip', 1]]]);
    });

    it('draws an event on the person\u2019s day, not the UTC day, far from UTC', () => {
        // Tue 29 Dec 20:00 UTC is Wed 30 Dec 09:00 in Auckland (UTC+13 in summer).
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'Pacific/Auckland',
            tasks: [],
            events: [event({ id: 'e', startsAt: '2026-12-29T20:00:00Z', endsAt: '2026-12-29T21:00:00Z' })],
        });

        expect(column(days, '2026-12-29')?.placed).toEqual([]);
        expect(column(days, '2026-12-30')?.placed.map((item) => [item.startMinute, item.endMinute])).toEqual([
            [540, 600],
        ]);
    });

    it('draws an event after a clock change at the right hour in the same week', () => {
        // London goes from GMT to BST at 01:00 UTC on Sun 28 Mar 2027. 12:00 UTC is 12:00 on Monday, 13:00 on Sunday.
        const london = buildWeek({
            weekStart: '2027-03-22',
            timeZone: 'Europe/London',
            tasks: [],
            events: [
                event({ id: 'mon', startsAt: '2027-03-22T12:00:00Z', endsAt: '2027-03-22T13:00:00Z' }),
                event({ id: 'sun', startsAt: '2027-03-28T12:00:00Z', endsAt: '2027-03-28T13:00:00Z' }),
            ],
        });
        expect(column(london, '2027-03-22')?.placed[0]?.startMinute).toBe(720);
        expect(column(london, '2027-03-28')?.placed[0]?.startMinute).toBe(780);

        // New York goes from EST to EDT on Sun 14 Mar 2027.
        const newYork = buildWeek({
            weekStart: '2027-03-08',
            timeZone: 'America/New_York',
            tasks: [],
            events: [event({ id: 'sun', startsAt: '2027-03-14T17:00:00Z', endsAt: '2027-03-14T18:00:00Z' })],
        });
        expect(column(newYork, '2027-03-14')?.placed[0]?.startMinute).toBe(780);
    });

    it('keeps a task that ends at midnight on its own day', () => {
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'UTC',
            events: [],
            tasks: [task({ id: 'late', dueOn: '2026-12-29', startMinute: 1380, durationMinutes: 60 })],
        });

        expect(column(days, '2026-12-29')?.placed.map((item) => [item.startMinute, item.endMinute])).toEqual([
            [1380, 1440],
        ]);
        expect(column(days, '2026-12-30')?.placed).toEqual([]);
    });
});

describe('list groups', () => {
    it('puts next Monday in Later, not This week', () => {
        // Wed 30 Dec 2026: this week ends Sun 3 Jan 2027.
        const groups = groupTasks(
            [task({ id: 'sunday', dueOn: '2027-01-03' }), task({ id: 'monday', dueOn: '2027-01-04' })],
            '2026-12-30',
        );

        const idsOf = (key: string) => groups.find((group) => group.key === key)?.tasks.map((item) => item.id);
        expect(idsOf('week')).toEqual(['sunday']);
        expect(idsOf('later')).toEqual(['monday']);
    });
});
