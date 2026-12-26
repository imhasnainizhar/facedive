import { describe, expect, it } from 'vitest';
import { weekDays, weekdayName } from './dates';
import { instantAt, isoOfInstant } from './zone';

describe('a clock time around a clock change', () => {
    it('moves forward when it is skipped, on either side of UTC', () => {
        // New York skips 02:00 to 03:00 on 14 March 2027, London 01:00 to 02:00 on 28 March 2027.
        const newYork = instantAt({ date: '2027-03-14', minute: 150 }, 'America/New_York');
        const london = instantAt({ date: '2027-03-28', minute: 90 }, 'Europe/London');

        expect(isoOfInstant(newYork)).toBe('2027-03-14T07:30:00.000Z');
        expect(isoOfInstant(london)).toBe('2027-03-28T01:30:00.000Z');
    });

    it('is the first of the two when it comes twice, on either side of UTC', () => {
        const newYork = instantAt({ date: '2026-11-01', minute: 90 }, 'America/New_York');
        const london = instantAt({ date: '2026-10-25', minute: 90 }, 'Europe/London');

        expect(isoOfInstant(newYork)).toBe('2026-11-01T05:30:00.000Z');
        expect(isoOfInstant(london)).toBe('2026-10-25T00:30:00.000Z');
    });
});

it('has a week for dates at the ends of the calendar', () => {
    expect(weekDays('0050-05-30')[1]).toBe('0050-05-31');
    expect(weekDays('9999-12-27').map(weekdayName)).toEqual(['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']);
});
