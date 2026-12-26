import { describe, expect, it } from 'vitest';
import { rowsWith } from '../calendar/changes';
import { createStore } from '../calendar/store';
import type { ItemApi } from '../calendar/api';
import type { AgentApi, Outcome } from './api';
import { closeAgent, createAgent } from './store';
import type { Follow } from './live';
import { change, task, turn } from './fixtures';
import type { Chat, Task, Turn } from '@/types';

const MODEL = { provider: 'anthropic', id: 'm', name: 'M' } as const;
const CHAT: Chat = { id: 'c1', title: 'Plan', model: MODEL, updatedAt: '2026-12-26T09:00:00Z' };
const never = <T>() => new Promise<T>(() => {});

/** An agent API that answers as the test says, and a calendar store that holds one stale task. */
function setup(held: Task[] = []) {
    const sent: { key: string; message: string }[] = [];
    const replies: ((reply: Outcome<{ chat: Chat; turn: Turn }>) => void)[] = [];
    const opened = new Map<string, Turn[]>();
    const undone = new Map<string, ReturnType<typeof change>>();
    const told: string[] = [];
    const followed: Follow[] = [];

    const api: AgentApi = {
        sendTurn: ({ key, message }) => {
            sent.push({ key, message });
            return new Promise((resolve) => replies.push(resolve));
        },
        stopTurn: () => never(),
        undoTurn: () => never(),
        undoChange: (id) => {
            const back = undone.get(id);
            return Promise.resolve(
                back === undefined
                    ? {
                          ok: false,
                          message: 'This was changed again since, so it was left as it is',
                          code: 'changed_since',
                      }
                    : { ok: true, value: back },
            );
        },
        answerChange: () => never(),
        listChats: () => Promise.resolve({ ok: true, value: [CHAT] }),
        openChat: (id) => Promise.resolve({ ok: true, value: { chat: CHAT, turns: opened.get(id) ?? [] } }),
        deleteChat: () => never(),
    };
    const slow: ItemApi = {
        task: {
            create: () => never(),
            update: () => never(),
            remove: () => never(),
            restore: () => never(),
        },
        event: { create: () => never(), update: () => never(), remove: () => never(), restore: () => never() },
    };
    const calendar = createStore({
        api: slow,
        tick: (() => {
            let time = 0;
            return () => ++time;
        })(),
    });
    const agent = createAgent({
        api,
        calendar,
        key: (() => {
            let n = 0;
            return () => `key-${++n}`;
        })(),
        follow: (options) => {
            followed.push(options);
            return () => {};
        },
    });
    agent.onProblem((message) => told.push(message));
    const shown = () => [...rowsWith({ rows: held, askedAt: 0 }, calendar.read().changes.task).values()];
    const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
    return { agent, calendar, sent, replies, opened, undone, told, followed, shown, settled };
}

describe('sending a message', () => {
    it('sends once however often it is pressed, and again with the same key after a lost answer', async () => {
        const page = setup();
        page.agent.actions.setDraft('Move my call');
        void page.agent.actions.send();
        void page.agent.actions.send();
        await page.settled();
        expect(page.sent).toHaveLength(1);

        page.replies.shift()?.({ ok: false, message: 'Could not reach the server.', code: 'offline' });
        await page.settled();
        expect(page.agent.read().draft).toBe('Move my call');

        void page.agent.actions.send();
        await page.settled();
        expect(page.sent.map(({ key }) => key)).toEqual(['key-1', 'key-1']);
    });

    it('keeps the text when the agent is busy, and sends it under a new key', async () => {
        const page = setup();
        page.agent.actions.setDraft('Move my call');
        void page.agent.actions.send();
        await page.settled();
        page.replies.shift()?.({ ok: false, message: 'Wait for it to finish.', code: 'busy' });
        await page.settled();

        expect(page.agent.read().draft).toBe('Move my call');
        expect(page.told).toEqual(['Wait for it to finish.']);
        void page.agent.actions.send();
        await page.settled();
        expect(page.sent.map(({ key }) => key)).toEqual(['key-1', 'key-2']);
    });
});

describe('the agent changing the calendar', () => {
    it('shows each change once, and never those of an old turn when its chat is opened', async () => {
        const page = setup([task({ id: 'a', title: 'Before' })]);
        const old = change({ id: 'x', item: task({ id: 'a', title: 'Old turn' }) });
        const running = turn({ id: 't1' }, change({ id: 'y', item: task({ id: 'b', title: 'New' }) }));
        page.opened.set('c1', [turn({ id: 't0', status: 'done' }, old), running]);
        await page.agent.start();
        expect(page.shown().map(({ title }) => title)).toEqual(['Before']);

        const live = running;
        page.followed[0]?.onTurn(live);
        expect(page.shown().map(({ title }) => title)).toEqual(['Before', 'New']);

        // A repeat of the same event does not undo what came after it.
        page.calendar.applyFromAgent('task', 'b', task({ id: 'b', title: 'Later' }));
        page.followed[0]?.onTurn(live);
        expect(page.shown().map(({ title }) => title)).toEqual(['Before', 'Later']);
    });

    it('keeps what the person typed and has not saved when the agent changes the same item', () => {
        const page = setup([task({ id: 'a', title: 'Call Bob' })]);
        void page.calendar.update('task', 'a', { title: 'Call Bobby' });
        page.calendar.applyFromAgent('task', 'a', task({ id: 'a', title: 'Call Bob', dueOn: '2026-12-29' }));

        expect(page.shown().map(({ title, dueOn }) => [title, dueOn])).toEqual([['Call Bobby', '2026-12-29']]);
    });

    it('removes a task the agent deleted after the person pressed Delete, once', async () => {
        const page = setup([task({ id: 'a' })]);
        const asked = change({ id: 'x', action: 'delete', state: 'asked' });
        page.opened.set('c1', [turn({ id: 't0', status: 'done' }, asked)]);
        await page.agent.start();
        const reply = change({ id: 'x', action: 'delete', state: 'applied', item: null });
        page.undone.set('x', reply);
        await page.agent.actions.undo(asked);

        expect(page.shown()).toEqual([]);
        expect(page.agent.read().turns[0]?.parts[0]).toEqual({ kind: 'change', change: reply });
    });

    it("tells the server's sentence when undo finds the item changed, and leaves everything alone", async () => {
        const page = setup([task({ id: 'a', title: 'Mine' })]);
        const applied = change({ id: 'x' });
        page.opened.set('c1', [turn({ id: 't0', status: 'done' }, applied)]);
        await page.agent.start();
        await page.agent.actions.undo(applied);

        expect(page.told).toEqual(['This was changed again since, so it was left as it is']);
        expect(page.shown().map(({ title }) => title)).toEqual(['Mine']);
        expect(page.agent.read().turns[0]?.parts[0]).toEqual({ kind: 'change', change: applied });
    });
});

describe('an agent whose person is gone', () => {
    it('sends nothing, shows nothing and keeps no draft', async () => {
        const page = setup();
        page.agent.actions.setDraft('Move my call');
        page.agent.end();
        void page.agent.actions.send();
        page.agent.actions.setDraft('more');
        await page.settled();

        expect(page.sent).toEqual([]);
        expect(page.agent.read().draft).toBe('');
        expect(page.agent.isEnded()).toBe(true);
        closeAgent();
    });

    it('ignores the answer of a message sent before', async () => {
        const page = setup();
        page.agent.actions.setDraft('Move my call');
        void page.agent.actions.send();
        await page.settled();
        page.agent.end();
        page.replies.shift()?.({ ok: true, value: { chat: CHAT, turn: turn({ id: 't1' }, change({ id: 'x' })) } });
        await page.settled();

        expect(page.agent.read().turns).toEqual([]);
        expect(page.followed).toEqual([]);
    });
});

describe('a new chat', () => {
    it('starts with the default model, not the one picked before it (BR-AGT-25)', () => {
        const page = setup();
        page.agent.actions.setModel({ provider: 'openai', id: 'gpt-6', name: 'GPT 6' });
        expect(page.agent.read().picked?.id).toBe('gpt-6');

        page.agent.actions.newChat();

        expect(page.agent.read().picked).toBeNull();
    });
});
