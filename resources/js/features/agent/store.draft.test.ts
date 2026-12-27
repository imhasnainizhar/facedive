import { describe, expect, it, vi } from 'vitest';
import type { AgentApi, Sent } from './api';
import { turn } from './fixtures';
import { createAgent } from './store';
import type { Chat } from '@/types';

const MODEL = { provider: 'anthropic', id: 'm', name: 'M' } as const;
const DRAFT: Chat = { id: 'c2', title: 'Plan my week', model: MODEL, updatedAt: '2026-12-27T09:00:00Z' };

describe('Try again on a failed draft', () => {
    it('drafts the week again, in the new chat, and sends no ordinary message that may write on the calendar', async () => {
        const sendTurn = vi.fn();
        const sent: Sent = { chat: DRAFT, turn: turn({ id: 't2', chatId: 'c2', status: 'done' }) };
        const draftWeek = vi.fn(() => Promise.resolve({ ok: true as const, value: sent }));
        const api = { sendTurn, listChats: () => Promise.resolve({ ok: true, value: [] }) } as unknown as AgentApi;
        const agent = createAgent({ api, calendar: { applyFromAgent: () => {} }, week: { draftWeek } });
        const failed = { ...turn({ id: 't1', status: 'failed', message: 'Plan my week' }), draftWeek: '2026-12-28' };

        await agent.actions.retry(failed);

        expect(sendTurn).not.toHaveBeenCalled();
        expect(draftWeek).toHaveBeenCalledWith('2026-12-28');
        expect(agent.read().chat?.id).toBe('c2');
    });
});
