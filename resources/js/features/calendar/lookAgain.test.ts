import { describe, expect, it } from 'vitest';
import type { ItemApi } from './api';
import { rowsWith } from './changes';
import { createStore } from './store';
import { lookingAgainWaits } from './useLookAgain';
import type { Task } from '@/types';

const IDLE = { editing: false, focused: null, pressed: false, saving: false };

const task = (id: string): Task => ({
    id,
    title: id,
    status: 'todo',
    dueOn: null,
    startMinute: null,
    durationMinutes: null,
    tag: null,
    doneAt: null,
    files: [],
});

describe('looking again', () => {
    it('waits while something is typed, dragged or saved, and not for a focus that is only on a button', () => {
        const waiting = [
            { editing: true },
            { pressed: true },
            { saving: true },
            { focused: { tagName: 'TEXTAREA' } },
            { focused: { tagName: 'INPUT', type: 'text' } },
            { focused: { tagName: 'SELECT' } },
            { focused: { tagName: 'DIV', isContentEditable: true } },
        ];
        for (const busy of waiting) expect(lookingAgainWaits({ ...IDLE, ...busy }), JSON.stringify(busy)).toBe(true);

        for (const focused of [{ tagName: 'BUTTON' }, { tagName: 'INPUT', type: 'checkbox' }]) {
            expect(lookingAgainWaits({ ...IDLE, focused }), focused.tagName).toBe(false);
        }
    });

    it('shows a task added from Slack without taking back what was changed here since it was asked', () => {
        // The change is never answered: it is still being saved when the look comes back.
        const unanswered = () => new Promise<never>(() => {});
        const api = { task: { update: unanswered }, event: {} } as unknown as ItemApi;
        const store = createStore({ api, tick: () => 1 });
        const held = [task('mine'), task('deleted elsewhere')];
        void store.update('task', 'mine', { title: 'typed here' });
        expect(store.isSaving()).toBe(true);

        store.refreshTasks([task('mine'), task('from Slack')], held, {
            from: '2026-12-28',
            to: '2027-01-03',
            askedAt: 2,
        });

        const shown = rowsWith({ rows: held, askedAt: 0 }, store.read().changes.task);
        expect([...shown.values()].map(({ title }) => title)).toEqual(['typed here', 'from Slack']);
    });
});
