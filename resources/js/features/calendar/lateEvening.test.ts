import { describe, expect, it } from 'vitest';
import { buildWeek, fitLanes } from './placement';
import type { Task } from '@/types';

const task = (id: string, startMinute: number): Task => ({
    id,
    title: id,
    status: 'todo',
    dueOn: '2026-12-29',
    startMinute,
    durationMinutes: 5,
    tag: null,
    doneAt: null,
    files: [],
});

describe('"+N" buttons late in the evening', () => {
    it('merges two groups whose buttons would be drawn on top of each other at the bottom of the day', () => {
        // 23:05 and 23:55: the lower button is moved up to stay inside the day, which puts it over the first.
        const days = buildWeek({
            weekStart: '2026-12-28',
            timeZone: 'UTC',
            events: [],
            tasks: [
                ...['a', 'b', 'c'].map((id) => task(id, 23 * 60 + 5)),
                ...['d', 'e', 'f'].map((id) => task(id, 23 * 60 + 55)),
            ],
        });

        const { more } = fitLanes(days.find((day) => day.date === '2026-12-29')?.placed ?? [], 1);
        expect(more.map(({ items }) => items.map((item) => item.id))).toEqual([['b', 'c', 'e', 'f']]);
    });
});
