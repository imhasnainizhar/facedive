import { describe, expect, it } from 'vitest';
import { partOn, rangeOf, selectedRange } from './select';

const from = (minute: number, to: number) => selectedRange({ date: '2026-12-29', minute }, to);

describe('selecting a range', () => {
    it('runs from the quarter hour pressed in to the nearest one at the pointer', () => {
        expect(from(608, 694)).toEqual({ date: '2026-12-29', startMinute: 600, durationMinutes: 90 });
    });

    it('goes up as well as down, keeping the quarter hour pressed in', () => {
        expect(from(608, 542)).toMatchObject({ startMinute: 540, durationMinutes: 75 });
    });

    it('is never under 15 minutes, whichever way the pointer has gone', () => {
        expect(from(608, 611)).toMatchObject({ startMinute: 600, durationMinutes: 15 });
        expect(from(608, 605)).toMatchObject({ startMinute: 600, durationMinutes: 15 });
    });

    it('ends by midnight, also when pressed on the last line of the day', () => {
        expect(from(1380, 1440)).toMatchObject({ startMinute: 1380, durationMinutes: 60 });
        expect(from(1440, 1440)).toMatchObject({ startMinute: 1425, durationMinutes: 15 });
        expect(from(1440, 1380)).toMatchObject({ startMinute: 1380, durationMinutes: 60 });
    });
});

const values = { date: '2026-12-29', startMinute: 1380, durationMinutes: 120 };

describe('the range the panel holds', () => {
    it('is none without a time', () => {
        expect(rangeOf('task', { ...values, startMinute: null })).toBeNull();
    });

    it('stops at midnight for a task', () => {
        expect(rangeOf('task', values)).toMatchObject({ durationMinutes: 60 });
    });

    it('shows the rest of an event over midnight on the next day, and nothing on other days', () => {
        const range = rangeOf('event', values)!;

        expect(partOn(range, '2026-12-29')).toEqual({ startMinute: 1380, endMinute: 1440 });
        expect(partOn(range, '2026-12-30')).toEqual({ startMinute: 0, endMinute: 60 });
        expect(partOn(range, '2026-12-31')).toBeNull();
        expect(partOn({ ...range, date: '' }, '2026-12-29')).toBeNull();
    });
});
