import { describe, expect, it, vi } from 'vitest';
import type { MemoryApi } from './api';
import { createDrafts, NEW } from './drafts';
import type { Memory } from '@/types';

const values = { kind: 'preference' as const, text: 'Likes mornings', happenedOn: '2026-12-27' };
const stored: Memory = {
    id: 'm1',
    kind: 'preference',
    text: 'Likes mornings',
    happenedOn: null,
    source: 'person',
    updatedAt: '2026-12-27T09:00:00Z',
};
const lost = { ok: false as const, message: 'Could not reach the server.', code: 'offline' };

function setup() {
    let n = 0;
    const addMemory = vi.fn<MemoryApi['addMemory']>(() => Promise.resolve({ ok: true, value: stored }));
    const editMemory = vi.fn<MemoryApi['editMemory']>((_, input) =>
        Promise.resolve({ ok: true, value: { ...stored, text: input.text } }),
    );
    const drafts = createDrafts({ api: { addMemory, editMemory }, key: () => `key-${++n}` });
    const keys = () => addMemory.mock.calls.map(([input]) => input.key);
    return { drafts, addMemory, editMemory, keys };
}

describe('Remember this', () => {
    it('sends the same key again after a lost reply, and a new one after it was kept', async () => {
        const { drafts, addMemory, keys } = setup();
        addMemory.mockResolvedValueOnce(lost);
        drafts.open(NEW);

        await drafts.save(NEW, values);
        await drafts.save(NEW, values);
        await drafts.save(NEW, values);

        expect(keys()).toEqual(['key-1', 'key-1', 'key-2']);
    });

    it('keeps what was retyped after a lost reply, without a second memory', async () => {
        const { drafts, addMemory, editMemory } = setup();
        addMemory.mockResolvedValueOnce(lost);
        await drafts.save(NEW, values);

        const saved = await drafts.save(NEW, { ...values, text: 'Likes evenings' });

        expect(editMemory).toHaveBeenCalledWith('m1', { kind: 'preference', text: 'Likes evenings' });
        expect(saved.ok && saved.value.text).toBe('Likes evenings');
    });

    it('stores it once when the form is sent again while the first send is under way', async () => {
        const { drafts, addMemory, keys } = setup();
        const answers: (() => void)[] = [];
        addMemory.mockImplementation(
            () => new Promise((resolve) => answers.push(() => resolve({ ok: true, value: stored }))),
        );
        drafts.open(NEW);
        const sends = [drafts.save(NEW, values), drafts.save(NEW, values)];

        for (const answer of answers) answer();
        await Promise.all(sends);

        expect(keys()).toEqual(['key-1', 'key-1']);
        expect(drafts.read()).toEqual({ open: null, drafts: {} });
    });

    it('keeps what was typed while an earlier send was under way as another memory', async () => {
        const { drafts, keys } = setup();
        drafts.open(NEW);
        const sending = drafts.save(NEW, values);
        drafts.write(NEW, { ...values, text: 'Likes evenings' });
        await sending;

        expect(drafts.read().drafts[NEW]?.text).toBe('Likes evenings');
        await drafts.save(NEW, { ...values, text: 'Likes evenings' });
        expect(keys()).toEqual(['key-1', 'key-2']);
    });
});

describe('a half-typed memory', () => {
    it('is still there after another row was opened', () => {
        const { drafts } = setup();
        drafts.open(NEW);
        drafts.write(NEW, values);

        drafts.open('m1');
        drafts.open(NEW);

        expect(drafts.read().drafts[NEW]?.text).toBe('Likes mornings');
    });
});
