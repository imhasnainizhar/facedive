import { describe, expect, it } from 'vitest';
import { canMove, canResize, dropped } from './drag';
import type { Grab, Subject, Target } from './drag';
import { edgeScrollStep, grabbedAt, headed } from './edgeScroll';
import { createStore } from './store';
import type { Event, Task } from '@/types';

const ZONE = 'Europe/London';

const task = (over: Partial<Task> = {}): Subject => ({
    kind: 'task',
    item: {
        id: 't1',
        title: 'Write',
        status: 'todo',
        dueOn: '2026-12-29',
        startMinute: 600,
        durationMinutes: 60,
        tag: null,
        doneAt: null,
        files: [],
        ...over,
    },
});

const event = (startsAt: string, endsAt: string, over: Partial<Event> = {}): Subject => ({
    kind: 'event',
    item: {
        id: 'e1',
        title: 'Call',
        startsAt,
        endsAt,
        source: 'own',
        allDay: false,
        editable: true,
        readOnlyWhy: null,
        link: null,
        ...over,
    },
});

function drop(subject: Subject, grabbed: [string, number], to: [string, number], more: Partial<Grab & Target> = {}) {
    const grab: Grab = {
        subject,
        mode: more.mode ?? 'move',
        from: more.from ?? 'hours',
        at: { date: grabbed[0], minute: grabbed[1] },
    };
    return dropped(grab, { date: to[0], minute: to[1], over: more.over ?? 'hours' }, ZONE).item;
}

describe('moving', () => {
    it('does not jump to the pointer when taken in the middle, and starts on a quarter hour', () => {
        const moved = drop(task({ startMinute: 605 }), ['2026-12-29', 640], ['2026-12-29', 702]);

        expect(moved).toMatchObject({ startMinute: 660, durationMinutes: 60 });
    });

    it('keeps a time off the quarter hour when only the day changes', () => {
        const moved = drop(task({ startMinute: 605 }), ['2026-12-29', 640], ['2026-12-31', 643]);

        expect(moved).toMatchObject({ dueOn: '2026-12-31', startMinute: 605 });
    });

    it('stops a task at midnight, and gives one without a time 60 minutes', () => {
        expect(drop(task(), ['2026-12-29', 600], ['2026-12-29', 1440])).toMatchObject({ startMinute: 1380 });

        const untimed = task({ startMinute: null, durationMinutes: null });
        expect(drop(untimed, ['2026-12-29', 0], ['2026-12-30', 868], { from: 'row' })).toMatchObject({
            dueOn: '2026-12-30',
            startMinute: 855,
            durationMinutes: 60,
        });
    });

    it('keeps the real length of an event moved onto the night the clocks go forward', () => {
        // 28 March 2027, London: 01:00 to 02:00 does not happen.
        const night = event('2027-03-27T00:30:00.000Z', '2027-03-27T02:30:00.000Z');

        expect(drop(night, ['2027-03-27', 60], ['2027-03-28', 60])).toMatchObject({
            startsAt: '2027-03-28T00:30:00.000Z',
            endsAt: '2027-03-28T02:30:00.000Z',
        });
    });

    it('moves an event over midnight as one when taken by its second part', () => {
        const late = event('2026-12-29T23:00:00.000Z', '2026-12-30T01:00:00.000Z');

        expect(drop(late, ['2026-12-30', 30], ['2026-12-31', 0])).toMatchObject({
            startsAt: '2026-12-30T22:30:00.000Z',
            endsAt: '2026-12-31T00:30:00.000Z',
        });
    });
});

describe('resizing', () => {
    it('ends where the pointer is on the night the clocks go forward', () => {
        const night = event('2027-03-28T00:30:00.000Z', '2027-03-28T00:45:00.000Z');

        expect(drop(night, ['2027-03-28', 45], ['2027-03-28', 180], { mode: 'resize' })).toMatchObject({
            endsAt: '2027-03-28T02:00:00.000Z',
        });
    });

    it('does not shorten an event dragged longer in the hour the clocks show twice', () => {
        // 25 October 2026, London: it ends at the second 01:30.
        const night = event('2026-10-24T23:30:00.000Z', '2026-10-25T01:30:00.000Z');

        expect(drop(night, ['2026-10-25', 90], ['2026-10-25', 105], { mode: 'resize' })).toMatchObject({
            endsAt: '2026-10-25T01:45:00.000Z',
        });
    });

    it('goes in quarter hours, not below 15 minutes and not past a task’s midnight', () => {
        const at = (subject: Subject, minute: number) =>
            drop(subject, ['2026-12-29', 660], ['2026-12-29', minute], { mode: 'resize' });

        expect(at(task(), 682)).toMatchObject({ durationMinutes: 75 });
        expect(at(task(), 0)).toMatchObject({ durationMinutes: 15 });
        expect(at(task({ startMinute: 1380 }), 800)).toMatchObject({ durationMinutes: 60 });
    });

    it('is offered on the last part of an event only', () => {
        const late = event('2026-12-29T22:00:00.000Z', '2026-12-30T01:00:00.000Z');
        const untilMidnight = event('2026-12-29T22:00:00.000Z', '2026-12-30T00:00:00.000Z');

        expect(canResize(late, '2026-12-29', ZONE)).toBe(false);
        expect(canResize(late, '2026-12-30', ZONE)).toBe(true);
        expect(canResize(untilMidnight, '2026-12-29', ZONE)).toBe(true);
    });
});

it('leaves done tasks and events that cannot be edited where they are', () => {
    expect(canMove(task({ status: 'done' }))).toBe(false);
    expect(canMove(event('2026-12-29T09:00:00Z', '2026-12-29T10:00:00Z', { editable: false }))).toBe(false);
});

it('keeps the time of a timed item taken over the day heads', () => {
    const moved = drop(task(), ['2026-12-29', 600], ['2026-12-30', 300], { over: 'row' });

    expect(moved).toMatchObject({ dueOn: '2026-12-30', startMinute: 600 });
});

it('does not scroll an edge the pointer has not moved toward since the grab', () => {
    // Taken 16px into the top zone of a box from 100 to 700, then moved sideways only.
    const still = headed(grabbedAt(116), 116);

    expect(edgeScrollStep(116, still, 100, 700)).toBe(0);
    expect(edgeScrollStep(104, headed(still, 104), 100, 700)).toBeLessThan(0);
});

it('does not send a drop made on a change, from the panel too, that is then refused', async () => {
    const sent: unknown[] = [];
    const refused = { ok: false, message: 'No', code: null } as const;
    const store = createStore({
        api: {
            event: {} as never,
            task: {
                update: (_id: string, patch: unknown) => {
                    sent.push(patch);
                    return Promise.resolve(refused);
                },
            } as never,
        },
    });

    void store.update('task', 't1', { dueOn: '2026-12-30' });
    const drop = store.update('task', 't1', { startMinute: 720 }, undefined, true);

    expect((await drop).ok).toBe(false);
    expect(sent).toEqual([{ dueOn: '2026-12-30' }]);
    expect(store.isSaving()).toBe(false);
});
