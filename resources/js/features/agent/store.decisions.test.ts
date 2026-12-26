import { describe, expect, it } from 'vitest';
import type { AgentApi, Failure, Opened, Outcome } from './api';
import { UNREADABLE } from './api';
import { change, turn } from './fixtures';
import type { Follow } from './live';
import { createAgent } from './store';
import type { Chat, Turn } from '@/types';

const MODEL = { provider: 'anthropic', id: 'm', name: 'M' } as const;
const CHAT: Chat = { id: 'c1', title: 'Plan', model: MODEL, updatedAt: '2026-12-26T09:00:00Z' };
const never = <T>() => new Promise<T>(() => {});
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

/** An agent whose answers to changes and to opening the chat are the test's own. */
function setup(over: Partial<AgentApi> = {}) {
    const opened: { value: Opened } = { value: { chat: CHAT, turns: [] } };
    const followed: Follow[] = [];
    const sent: string[] = [];
    const api: AgentApi = {
        sendTurn: ({ key }) => {
            sent.push(key);
            return Promise.resolve({ ok: false, message: 'Bad gateway', code: null, status: 504 });
        },
        stopTurn: () => never(),
        undoTurn: () => never(),
        undoChange: () => never(),
        answerChange: () => never(),
        listChats: () => Promise.resolve({ ok: true, value: [CHAT] }),
        openChat: () => Promise.resolve({ ok: true, value: opened.value }),
        deleteChat: () => never(),
        ...over,
    };
    let n = 0;
    const applied: string[] = [];
    const agent = createAgent({
        api,
        calendar: { applyFromAgent: (_kind, id, row) => void applied.push(`${id}:${row === null ? 'gone' : 'row'}`) },
        key: () => `key-${++n}`,
        follow: (options) => {
            followed.push(options);
            return () => {};
        },
    });
    return { agent, opened, followed, sent, applied };
}

const failed = (over: Partial<Failure>): Outcome<never> => ({
    ok: false,
    message: 'Could not reach the server.',
    code: null,
    ...over,
});

describe('a request about a change that did not get through', () => {
    it('is a problem, not a refusal, so Undo and Delete stay (BH-AGT-13)', async () => {
        for (const lost of [failed({ code: 'offline' }), failed({ status: 502 })]) {
            const applied = change({ id: 'x' });
            const page = setup({ undoChange: () => Promise.resolve(lost) });
            page.opened.value = { chat: CHAT, turns: [turn({ id: 't0', status: 'done' }, applied)] };
            await page.agent.start();
            await page.agent.actions.undo(applied);

            expect(page.agent.read().refused).toEqual({});
            expect(page.agent.read().problem).toBe('Could not reach the server.');
        }
    });

    it('is a refusal only when the server says 409', async () => {
        const applied = change({ id: 'x' });
        const page = setup({
            undoChange: () =>
                Promise.resolve(failed({ status: 409, code: 'changed_since', message: 'Changed since.' })),
        });
        page.opened.value = { chat: CHAT, turns: [turn({ id: 't0', status: 'done' }, applied)] };
        await page.agent.start();
        await page.agent.actions.undo(applied);

        expect(page.agent.read().refused).toEqual({ x: 'Changed since.' });
        expect(page.agent.read().problem).toBeNull();
    });
});

describe('a delete question that was answered the other way elsewhere', () => {
    it('is read again, so the card shows what it is now and the calendar follows', async () => {
        const asking = change({ id: 'x', action: 'delete', state: 'asked' });
        const page = setup({
            answerChange: () =>
                Promise.resolve(failed({ status: 409, code: 'answered', message: 'You already answered.' })),
        });
        page.opened.value = { chat: CHAT, turns: [turn({ id: 't0', status: 'done' }, asking)] };
        await page.agent.start();
        page.opened.value = {
            chat: CHAT,
            turns: [
                turn({ id: 't0', status: 'done' }, change({ id: 'x', action: 'delete', state: 'applied', item: null })),
            ],
        };
        await page.agent.actions.answer(asking, false);

        const part = page.agent.read().turns[0]?.parts[0];
        expect(part?.kind === 'change' ? part.change.state : null).toBe('applied');
        expect(page.agent.read().refused).toEqual({});
        expect(page.applied).toEqual(['a:gone']);
    });

    it('keeps the question and says why when the same refusal comes without a new state', async () => {
        const asking = change({ id: 'x', action: 'delete', state: 'asked' });
        const page = setup({
            answerChange: () => Promise.resolve(failed({ status: 409, code: 'busy', message: 'Not now.' })),
        });
        page.opened.value = { chat: CHAT, turns: [turn({ id: 't0', status: 'done' }, asking)] };
        await page.agent.start();
        await page.agent.actions.answer(asking, true);

        expect(page.agent.read().refused).toEqual({ x: 'Not now.' });
        const part = page.agent.read().turns[0]?.parts[0];
        expect(part?.kind === 'change' ? part.change.state : null).toBe('asked');
    });
});

describe('a running turn the server cannot give', () => {
    it('leaves the screen as ended when it is gone', async () => {
        const page = setup();
        page.opened.value = { chat: CHAT, turns: [turn({ id: 't1' })] };
        await page.agent.start();
        expect(page.agent.read().runningId).toBe('t1');

        page.opened.value = { chat: CHAT, turns: [] };
        const read = await page.followed[0]?.read();

        expect(read).toEqual({ ok: true, value: null });
        expect(page.agent.read().runningId).toBeNull();
        expect(page.agent.read().turns[0]?.status).toBe('stopped');
    });

    it('goes on running when it is there but this page cannot read it', async () => {
        const page = setup();
        page.opened.value = { chat: CHAT, turns: [turn({ id: 't1' })] };
        await page.agent.start();

        page.opened.value = { chat: CHAT, turns: [], unreadable: ['t1'] };
        const read = await page.followed[0]?.read();

        expect(read?.ok).toBe(false);
        expect(read?.ok === false ? read.code : null).toBe(UNREADABLE);
        expect(page.agent.read().runningId).toBe('t1');
        expect(page.agent.read().turns[0]?.status).toBe('running');
    });
});

describe('a message whose answer was lost, then found in the chat', () => {
    it('is sent under a new key when the same words are sent again', async () => {
        const page = setup();
        await page.agent.start();
        page.agent.actions.setDraft('Yes');
        void page.agent.actions.send();
        await settled();
        expect(page.sent).toEqual(['key-1']);

        const stored: Turn = turn({ id: 't1', message: 'Yes', status: 'done' });
        page.opened.value = { chat: CHAT, turns: [stored] };
        await page.agent.actions.openChat('c1');
        void page.agent.actions.send();
        await settled();

        expect(page.sent).toEqual(['key-1', 'key-2']);
    });
});
