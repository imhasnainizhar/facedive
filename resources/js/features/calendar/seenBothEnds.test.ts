import { describe, expect, it } from 'vitest';
import { eventForm, seenOf } from './form';
import type { Event } from '@/types';

const event: Event = {
    id: 'e1',
    title: 'Standup',
    startsAt: '2026-12-29T09:00:00Z',
    endsAt: '2026-12-29T09:30:00Z',
    source: 'google',
    allDay: false,
    editable: true,
    readOnlyWhy: null,
    link: null,
};

describe('saving a time of a Google event (J2)', () => {
    it('says which start and end were seen when only the length changes', () => {
        const patch = eventForm.patch(event, { ...eventForm.valuesOf(event, 'UTC'), durationMinutes: 60 }, 'UTC');

        expect(seenOf(event, patch)).toEqual({ startsAt: event.startsAt, endsAt: event.endsAt });
    });
});
