import { describe, expect, it } from 'vitest';
import { eventForm, taskForm } from './form';
import type { Event, Task } from '@/types';

const TASK: Task = {
    id: 'a',
    title: 'Plan',
    status: 'todo',
    dueOn: '2026-12-29',
    startMinute: 540,
    durationMinutes: 60,
    tag: 'work',
    doneAt: null,
    files: [],
};

describe('what a save sends', () => {
    it('is only what the person changed in a task', () => {
        const values = { ...taskForm.valuesOf(TASK, 'UTC'), title: 'Plan more' };

        expect(taskForm.patch(TASK, values, 'UTC')).toEqual({ title: 'Plan more' });
    });

    it('leaves an event in the repeated hour where it is when only its title changes', () => {
        // 00:30 UTC on 25 October 2026 is the first of two 01:30s in London; 01:30 UTC is the second.
        for (const startsAt of ['2026-10-25T00:30:00Z', '2026-10-25T01:30:00Z']) {
            const event: Event = {
                id: 'e',
                title: 'Call',
                startsAt,
                endsAt: '2026-10-25T02:30:00Z',
                source: 'own',
                allDay: false,
                editable: true,
                readOnlyWhy: null,
                link: null,
            };
            const values = { ...eventForm.valuesOf(event, 'Europe/London'), title: 'Call Rob' };

            expect(eventForm.patch(event, values, 'Europe/London')).toEqual({ title: 'Call Rob' });
        }
    });

    it('moves only the end when only the length of an event changes', () => {
        const event: Event = {
            id: 'e',
            title: 'Call',
            startsAt: '2026-10-25T01:30:00Z',
            endsAt: '2026-10-25T02:30:00Z',
            source: 'own',
            allDay: false,
            editable: true,
            readOnlyWhy: null,
            link: null,
        };
        const values = { ...eventForm.valuesOf(event, 'Europe/London'), durationMinutes: 30 };

        expect(eventForm.patch(event, values, 'Europe/London')).toEqual({ endsAt: '2026-10-25T02:00:00.000Z' });
    });
});

describe('what the panel refuses', () => {
    const titled = (title: string) => taskForm.errors({ ...taskForm.valuesOf(TASK, 'UTC'), title }).title;

    it('counts an emoji in a title as one character', () => {
        expect(titled('\u{1F600}'.repeat(200))).toBeUndefined();
        expect(titled('\u{1F600}'.repeat(201))).toBeDefined();
    });

    it('is a day the server does not keep', () => {
        const dated = (date: string) => taskForm.errors({ ...taskForm.valuesOf(TASK, 'UTC'), date }).date;

        expect(['1899-12-31', '2200-01-01', '0002-01-01', '20000-01-01'].map(dated)).not.toContain(undefined);
        expect(['1900-01-01', '2199-12-31'].map(dated)).toEqual([undefined, undefined]);
    });
});
