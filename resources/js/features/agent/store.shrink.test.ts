import { describe, expect, it } from 'vitest';
import type { AgentApi } from './api';
import { turn } from './fixtures';
import type { Follow } from './live';
import { pillOf } from './pill';
import { createAgent } from './store';
import type { Chat } from '@/types';

const CHAT: Chat = { id: 'c1', title: 'Plan', model: { provider: 'anthropic', id: 'm', name: 'M' }, updatedAt: 'x' };

describe('the agent shrunk to a pill', () => {
    it('keeps the draft and the live answer, then marks the answer that arrived', async () => {
        let follow: Follow | undefined;
        let stoppedFollowing = false;
        const agent = createAgent({
            api: {
                sendTurn: () => Promise.resolve({ ok: true, value: { chat: CHAT, turn: turn({ id: 't1' }) } }),
            } as unknown as AgentApi,
            calendar: { applyFromAgent: () => {} },
            follow: (options) => {
                follow = options;
                return () => {
                    stoppedFollowing = true;
                };
            },
        });
        agent.actions.setDraft('Move my call');
        await agent.actions.send();
        agent.actions.setDraft('And then');
        agent.actions.shrink();

        expect(pillOf(agent.read())).toEqual({ status: 'working', unread: false });
        expect(agent.read().draft).toBe('And then');
        expect(stoppedFollowing).toBe(false);

        follow?.onTurn(turn({ id: 't1', status: 'done' }));
        expect(pillOf(agent.read())).toEqual({ status: 'idle', unread: true });
    });
});
