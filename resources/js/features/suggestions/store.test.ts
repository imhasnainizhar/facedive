import { describe, expect, it, vi } from 'vitest';
import type { Outcome, SuggestionsApi } from './api';
import { createSuggestions } from './store';
import type { Suggestion } from '@/types';

const suggestion = (id: string, dueOn: string): Suggestion => ({
    id,
    taskId: null,
    title: 'Focus time',
    dueOn,
    startMinute: 540,
    durationMinutes: 60,
    tag: null,
    why: 'Your mornings are free',
});
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

function slowServer() {
    const replies: ((value: Outcome<never>) => void)[] = [];
    const wait = <T>() => new Promise<Outcome<T>>((resolve) => replies.push(resolve as (value: unknown) => void));
    const api: Pick<SuggestionsApi, 'listSuggestions' | 'accept' | 'dismiss'> = {
        listSuggestions: () => wait(),
        accept: () => wait(),
        dismiss: () => wait(),
    };
    const answer = async (at: number, value: unknown) => {
        replies[at]?.({ ok: true, value } as unknown as Outcome<never>);
        await settled();
    };
    return { api, answer };
}

describe('answers that come late', () => {
    it('keeps the week on screen when the week before it answers last', async () => {
        const server = slowServer();
        const store = createSuggestions({ api: server.api, applied: () => {} });
        store.watch({ from: '2026-12-21', to: '2026-12-27' });
        store.watch({ from: '2026-12-28', to: '2027-01-03' });

        await server.answer(1, [suggestion('next', '2026-12-29')]);
        await server.answer(0, [suggestion('last', '2026-12-22')]);

        expect(store.read().suggestions.map(({ id }) => id)).toEqual(['next']);
    });

    it('changes nothing for a person who signed out meanwhile', async () => {
        const server = slowServer();
        const applied = vi.fn();
        const store = createSuggestions({ api: server.api, applied });
        const accepting = store.accept(['a']);

        store.end();
        await server.answer(0, { changes: [], left: 0 });

        expect(await accepting).toBeNull();
        expect(applied).not.toHaveBeenCalled();
    });
});
