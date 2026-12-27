import { describe, expect, it } from 'vitest';
import { GONE } from './api';
import type { Failure, ItemApi, Outcome } from './api';
import { rowsWith } from './changes';
import { createStore, storeOf } from './store';
import type { Task } from '@/types';

const task = (over: Partial<Task> & Pick<Task, 'id'>): Task => ({
    title: over.id,
    status: 'todo',
    dueOn: null,
    startMinute: null,
    durationMinutes: null,
    tag: null,
    files: [],
    ...over,
    doneAt: over.doneAt ?? null,
});

const FIELDS = { title: 'Call Bob', dueOn: null, startMinute: null, durationMinutes: null, tag: null };
const LOST: Failure = { ok: false, message: 'Could not reach the server.', code: null };
const NOT_THERE: Failure = { ok: false, message: 'That item no longer exists.', code: GONE };

/** A server that holds tasks as the real one does and answers each request only when the test says so. */
function setup(held: Task[] = []) {
    const rows = new Map(held.map((row) => [row.id, row]));
    const byKey = new Map<string, string>();
    const waiting: { name: string; answer: (failure?: Failure) => void }[] = [];
    const sent: string[] = [];
    let time = 0;

    function reply<T>(name: string, act: () => Outcome<T>): Promise<Outcome<T>> {
        sent.push(name);
        return new Promise((resolve) => waiting.push({ name, answer: (failure) => resolve(failure ?? act()) }));
    }
    const saved = (row: Task | undefined) =>
        row === undefined ? NOT_THERE : ({ ok: true, value: { item: row, limit: null } } as const);

    const api: ItemApi = {
        task: {
            create: (key, fields) =>
                reply(`create ${fields.title}`, () => {
                    const id = byKey.get(key) ?? `real-${byKey.size + 1}`;
                    if (!byKey.has(key)) rows.set(id, task({ id, ...fields }));
                    byKey.set(key, id);
                    return saved(rows.get(id));
                }),
            update: (id, patch) =>
                reply(`update ${id} ${JSON.stringify(patch)}`, () => {
                    const row = rows.get(id);
                    if (row !== undefined) rows.set(id, { ...row, ...patch });
                    return saved(rows.get(id));
                }),
            remove: (id) => reply(`remove ${id}`, () => (rows.delete(id) ? { ok: true, value: undefined } : NOT_THERE)),
            restore: (id) =>
                reply(`restore ${id}`, () => {
                    const row = held.find((item) => item.id === id);
                    if (row !== undefined) rows.set(id, row);
                    return saved(row);
                }),
        },
        event: {
            create: () => Promise.resolve(NOT_THERE),
            update: () => Promise.resolve(NOT_THERE),
            remove: () => Promise.resolve(NOT_THERE),
            restore: () => Promise.resolve(NOT_THERE),
        },
    };
    const tick = () => ++time;
    const store = createStore({ api, tick });

    return {
        store,
        sent,
        rows,
        tick,
        /** Answers the request that waits longest. */
        async answer(failure?: Failure) {
            await new Promise((resolve) => setTimeout(resolve, 0));
            waiting.shift()?.answer(failure);
            await new Promise((resolve) => setTimeout(resolve, 0));
        },
        shown: (askedAt = 0, loaded: readonly Task[] = held) => [
            ...rowsWith({ rows: loaded, askedAt }, store.read().changes.task).values(),
        ],
    };
}

describe('changes that overlap', () => {
    it('ticks a task that is still being created, and shows it once', async () => {
        const page = setup();
        void page.store.create('task', 'key', FIELDS);
        void page.store.update('task', 'key', { status: 'done' });
        await page.answer();
        await page.answer();

        expect(page.shown().map(({ id, status }) => [id, status])).toEqual([['real-1', 'done']]);
        expect(page.rows.get('real-1')?.status).toBe('done');
    });

    it('does not bring a deleted task back when the save before it is answered', async () => {
        const page = setup([task({ id: 'a' })]);
        void page.store.update('task', 'a', { title: 'New' });
        void page.store.remove('task', 'a');
        await page.answer();
        expect(page.shown()).toEqual([]);

        await page.answer();
        expect(page.shown()).toEqual([]);
        expect(page.rows.size).toBe(0);
    });

    it('takes a task deleted in another tab as deleted', async () => {
        const page = setup([task({ id: 'a' })]);
        const removed = page.store.remove('task', 'a');
        await page.answer(NOT_THERE);

        expect((await removed).ok).toBe(true);
        expect(page.shown()).toEqual([]);
    });

    it('takes back only the change that failed', async () => {
        const page = setup([task({ id: 'a', title: 'Old' })]);
        void page.store.update('task', 'a', { title: 'New' });
        void page.store.update('task', 'a', { tag: 'work' });
        await page.answer(LOST);
        await page.answer();

        expect(page.shown().map(({ title, tag }) => [title, tag])).toEqual([['Old', 'work']]);
    });

    it('puts a task back when deleting it failed', async () => {
        const page = setup([task({ id: 'a' })]);
        void page.store.remove('task', 'a');
        await page.answer(LOST);

        expect(page.shown().map(({ id }) => id)).toEqual(['a']);
    });
});

describe('a create sent again with other content', () => {
    it('saves what was typed since the answer that was lost', async () => {
        const page = setup();
        void page.store.create('task', 'key', FIELDS);
        await page.answer();
        const again = page.store.create('task', 'key', { ...FIELDS, title: 'Call Rob' });
        await page.answer();
        await page.answer();

        expect((await again).ok).toBe(true);
        expect(page.sent.at(-1)).toBe('update real-1 {"title":"Call Rob"}');
        expect(page.shown().map(({ title }) => title)).toEqual(['Call Rob']);
    });
});

describe('pages older than the changes', () => {
    it('shows the changes over a page from the browser history, or one asked for before they were saved', async () => {
        const old = [task({ id: 'ticked' }), task({ id: 'deleted' })];
        const page = setup(old);
        const askedAt = page.tick();
        void page.store.update('task', 'ticked', { status: 'done' });
        void page.store.remove('task', 'deleted');
        void page.store.create('task', 'key', FIELDS);
        await page.answer();
        await page.answer();
        await page.answer();

        const expected = [
            ['ticked', 'done'],
            ['real-1', 'todo'],
        ];
        expect(page.shown(0).map(({ id, status }) => [id, status])).toEqual(expected);
        expect(page.shown(askedAt).map(({ id, status }) => [id, status])).toEqual(expected);
    });

    it('believes a page asked for after them', async () => {
        const page = setup([task({ id: 'a' })]);
        void page.store.update('task', 'a', { title: 'Mine' });
        await page.answer();

        const fresh = [task({ id: 'a', title: 'Changed in another tab' })];
        expect(page.shown(page.tick(), fresh).map(({ title }) => title)).toEqual(['Changed in another tab']);
    });

    it('shows an undone delete on a page that was opened after the delete', async () => {
        const gone = task({ id: 'a' });
        const page = setup([gone]);
        void page.store.remove('task', 'a');
        await page.answer();
        const askedAt = page.tick();
        void page.store.restore('task', gone);
        await page.answer();

        expect(page.shown(askedAt, []).map(({ id }) => id)).toEqual(['a']);
    });
});

it('gives the next person in the tab none of the last one\u2019s items', () => {
    const ada = storeOf('ada');
    ada.keepDraft({
        key: 'key',
        kind: 'task',
        target: { mode: 'create', kind: 'task', seed: { date: '', startMinute: null } },
        edits: { title: 'Private' },
        refusal: null,
    });

    expect(storeOf('ada').read().unsaved).toHaveLength(1);
    expect(storeOf('bob').read().unsaved).toEqual([]);
});
