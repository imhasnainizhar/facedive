import { describe, expect, it } from 'vitest';
import { GONE } from './api';
import type { Failure, ItemApi, Outcome } from './api';
import { closeStore, createStore, storeOf } from './store';

const FIELDS = { title: 'Therapy 3pm', dueOn: null, startMinute: null, durationMinutes: null, tag: null };
const LOST: Failure = { ok: false, message: 'Could not reach the server.', code: null };
const NOT_THERE: Failure = { ok: false, message: 'That item no longer exists.', code: GONE };

/** A server that answers each request when the test says so, and remembers what reached it. */
function slowServer() {
    const sent: string[] = [];
    const replies: (() => void)[] = [];
    const wait = (name: string): Promise<Outcome<never>> => {
        sent.push(name);
        return new Promise((resolve) => replies.push(() => resolve(LOST)));
    };
    const never = () => Promise.resolve(NOT_THERE);
    const api: ItemApi = {
        task: {
            create: (_key, fields) => wait(`create ${fields.title}`),
            update: (id) => wait(`update ${id}`),
            remove: never,
            restore: never,
        },
        event: { create: never, update: never, remove: never, restore: never },
    };
    return { api, sent, answer: () => replies.shift()?.() };
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('a store whose person is gone', () => {
    it('sends nothing more from its queue and reports no failure to the next person', async () => {
        const server = slowServer();
        const store = createStore({ api: server.api });
        const first = store.create('task', 'key', FIELDS);
        const second = store.update('task', 'key', { title: 'Therapy 4pm' });
        await settled();
        expect(server.sent).toEqual(['create Therapy 3pm']);

        store.close();
        server.answer();

        await expect(first).resolves.toEqual({ ok: true, value: undefined });
        await expect(second).resolves.toEqual({ ok: true, value: undefined });
        expect(server.sent).toEqual(['create Therapy 3pm']);
    });

    it('is closed by closeStore, so even the same person gets a new one', () => {
        const ada = storeOf('ada');
        closeStore();
        expect(storeOf('ada')).not.toBe(ada);
    });
});
