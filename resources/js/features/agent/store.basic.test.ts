import { describe, expect, it, vi } from 'vitest';
import type { AgentApi } from './api';
import { createAgent } from './store';
import type { Chat } from '@/types';

const CHAT: Chat = {
    id: 'c1',
    title: 'Plan',
    model: { provider: 'anthropic', id: 'm', name: 'M' },
    updatedAt: '2026-12-26T09:00:00Z',
};

describe('the agent panel of a person whose plan has no agent', () => {
    it('lists the old chats', async () => {
        const api = {
            listChats: () => Promise.resolve({ ok: true, value: [CHAT] }),
            openChat: () => Promise.resolve({ ok: true, value: { chat: CHAT, turns: [] } }),
        } as unknown as AgentApi;
        const store = createAgent({ api, calendar: { applyFromAgent: () => {} } });

        store.actions.show();

        await vi.waitFor(() => expect(store.read().chats).toEqual([CHAT]));
        expect(store.read().isOpen).toBe(true);
    });
});
