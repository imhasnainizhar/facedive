import { describe, expect, it } from 'vitest';
import { CLEARED_DATE, EMPTY_VALUES, typedDate } from './form';
import { heldRange, rangeOf } from './select';

const values = { ...EMPTY_VALUES, date: '2026-12-29', startMinute: 600, durationMinutes: 90 };

// A date box reports "" from the first digit of a day such as 03 until the date is whole again (B-1).
describe('typing a date', () => {
    const half = { ...values, ...typedDate('') };

    it('keeps the time and the length while the date is incomplete', () => {
        expect({ ...half, ...typedDate('2027-01-03') }).toEqual({ ...values, date: '2027-01-03' });
    });

    it('keeps the range on the grid until the date is whole', () => {
        const before = rangeOf('task', values);

        expect(heldRange(before, rangeOf('task', half))).toEqual(before);
    });

    it('takes the time away when the date is cleared on purpose', () => {
        const cleared = { ...values, ...CLEARED_DATE };

        expect(cleared).toMatchObject({ date: '', startMinute: null });
        expect(heldRange(rangeOf('task', values), rangeOf('task', cleared))).toBeNull();
    });
});
