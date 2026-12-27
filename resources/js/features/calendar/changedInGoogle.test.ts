import { afterEach, describe, expect, it, vi } from 'vitest';
import { rowsWith } from './changes';
import { editsKept } from './form';
import { createStore } from './store';
import type { Event } from '@/types';

const event = (over: Partial<Event> = {}): Event => ({
    id: 'e1',
    title: 'Standup',
    startsAt: '2026-12-29T09:00:00Z',
    endsAt: '2026-12-29T09:30:00Z',
    source: 'google',
    allDay: false,
    editable: true,
    readOnlyWhy: null,
    link: null,
    ...over,
});

afterEach(() => vi.unstubAllGlobals());

describe('saving over a change made in Google (BR-GOO-06)', () => {
    it('sends what the panel was opened with, and shows Google’s version when refused', async () => {
        const theirs = event({ title: 'Standup, renamed in Google' });
        const bodies: unknown[] = [];
        vi.stubGlobal('document', { cookie: '' });
        vi.stubGlobal('fetch', (_path: string, request: { body: string }) => {
            bodies.push(JSON.parse(request.body));
            return Promise.resolve(
                new Response(JSON.stringify({ code: 'changed_in_google', item: theirs }), { status: 409 }),
            );
        });
        const store = createStore();

        const outcome = await store.update('event', 'e1', { title: 'Mine' }, { title: 'Standup' });

        expect(bodies).toEqual([{ title: 'Mine', seen: { title: 'Standup' } }]);
        expect(outcome).toMatchObject({
            ok: false,
            message: 'This event was changed since you opened it. The newer version is shown now.',
        });
        const shown = rowsWith({ rows: [event()], askedAt: 0 }, store.read().changes.event);
        expect([...shown.values()]).toEqual([theirs]);
    });

    it('keeps what was typed in a field Google had not changed', () => {
        const typed = { title: 'Mine', startMinute: 600 };

        expect(editsKept(event(), event({ title: 'Theirs' }), typed)).toEqual({ startMinute: 600 });
        expect(editsKept(event(), event({ endsAt: '2026-12-29T10:00:00Z' }), typed)).toEqual({ title: 'Mine' });
    });
});
