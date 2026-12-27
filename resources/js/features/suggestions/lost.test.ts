import { describe, expect, it, vi } from 'vitest';
import type { SuggestionsApi } from './api';
import { createSuggestions } from './store';
import { OFFLINE } from '@/lib/http';

const WEEK = { from: '2026-12-28', to: '2027-01-03' };
const offline = () => Promise.resolve({ ok: false as const, message: 'Could not reach the server.', code: OFFLINE });
const none = () => Promise.resolve({ ok: true as const, value: [] });
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

const api = (over: Partial<SuggestionsApi>) => ({ listSuggestions: none, accept: offline, dismiss: offline, ...over });

describe('a lost connection', () => {
    it('reads the calendar again after Accept got no reply, and says it may have gone through', async () => {
        const reload = vi.fn();
        const store = createSuggestions({ api: api({}), applied: () => {}, reload });
        store.watch(WEEK);
        await settled();

        const answer = await store.accept(['a']);
        await settled();

        expect(reload).toHaveBeenCalledTimes(1);
        expect(answer?.ok === false && answer.message).toContain('may have gone through');
    });

    it('says that a week could not be read, until it is read', async () => {
        const listSuggestions = vi.fn<SuggestionsApi['listSuggestions']>(offline);
        const store = createSuggestions({ api: api({ listSuggestions }), applied: () => {}, reload: () => {} });
        store.watch(WEEK);
        await settled();
        expect(store.read().failed).toBe('Could not reach the server.');

        listSuggestions.mockImplementation(none);
        await store.refresh();
        expect(store.read().failed).toBeNull();
    });
});
