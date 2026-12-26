import { describe, expect, it } from 'vitest';
import { newDraft } from './form';
import { createStore } from './store';

describe('a draft that is kept again', () => {
    it('replaces the older one with the same key, so closing it leaves nothing behind', () => {
        const store = createStore();
        const draft = newDraft({ mode: 'create', kind: 'task', seed: { date: '2026-12-29', startMinute: null } });

        store.keepDraft({ ...draft, edits: { title: 'Call Bob' }, refusal: 'Too long.' });
        store.keepDraft({ ...draft, edits: { title: 'Call Rob' }, refusal: 'Still too long.' });
        expect(store.read().unsaved.map(({ edits }) => edits.title)).toEqual(['Call Rob']);

        store.dropDraft(draft.key);
        expect(store.read().unsaved).toEqual([]);
    });
});
