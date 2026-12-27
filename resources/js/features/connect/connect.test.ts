import { describe, expect, it } from 'vitest';
import type { AppChange } from '@/types';
import { cleanName, permissionsOf } from './consent';
import { appendPage, settle } from './list';

describe('what the consent page says an app asks for', () => {
    it('shows a scope it does not know instead of leaving it out', () => {
        const lines = permissionsOf(['planner', 'calendar.admin']);

        expect(lines.at(-1)).toEqual({ text: 'Something Facedive does not know: calendar.admin', known: false });
        expect(lines.some(({ known }) => known)).toBe(true);
    });

    it('does not let a name reverse or hide the words after it', () => {
        expect(cleanName('Cal\u202Eendar\u200B app\n')).toBe('Cal endar app');
        expect(cleanName('\u202E\u200B')).toBe('An app without a name');
    });
});

const change = (id: string, at: string, state: AppChange['state'] = 'applied'): AppChange => ({
    id,
    app: 'Claude',
    at,
    action: state === 'asked' ? 'delete' : 'add',
    itemKind: 'task',
    itemId: `item-${id}`,
    title: `Task ${id}`,
    detail: '',
    state,
    undoable: state === 'applied',
    item: null,
});

describe('the lists of changes by apps', () => {
    it('takes an answered question out of the questions and puts it among the changes in time order', () => {
        const lists = {
            asked: [change('b', '2026-12-28T10:00:00Z', 'asked')],
            changes: [change('c', '2026-12-28T11:00:00Z'), change('a', '2026-12-28T09:00:00Z')],
        };

        const now = settle(lists, { ...change('b', '2026-12-28T10:00:00Z', 'kept'), state: 'kept' });

        expect(now.asked).toEqual([]);
        expect(now.changes.map(({ id, state }) => [id, state])).toEqual([
            ['c', 'applied'],
            ['b', 'kept'],
            ['a', 'applied'],
        ]);
        expect(now.changes[1]?.app).toBe('Claude');
    });

    it('adds a page without repeating what a change in between pushed onto it', () => {
        const first = [change('c', '2026-12-28T11:00:00Z'), change('b', '2026-12-28T10:00:00Z')];
        const second = [change('b', '2026-12-28T10:00:00Z'), change('a', '2026-12-28T09:00:00Z')];

        expect(appendPage(first, second).map(({ id }) => id)).toEqual(['c', 'b', 'a']);
    });
});
