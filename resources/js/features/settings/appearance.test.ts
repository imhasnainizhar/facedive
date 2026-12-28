import { describe, expect, it } from 'vitest';
import { accentOfProps } from './accent';
import { changeAccent } from './appearance';
import type { Accent } from '@/types';

describe('changing the accent', () => {
    it('puts the old accent back when saving fails', async () => {
        const shown: Accent[] = ['red'];

        const outcome = await changeAccent({
            previous: 'red',
            next: 'green',
            apply: (accent) => shown.push(accent),
            save: async () => false,
        });

        expect(outcome).toBe('reverted');
        expect(shown.at(-1)).toBe('red');
    });

    it('keeps the new accent when saving works', async () => {
        const shown: Accent[] = [];

        const outcome = await changeAccent({
            previous: 'red',
            next: 'green',
            apply: (accent) => shown.push(accent),
            save: async () => true,
        });

        expect(outcome).toBe('saved');
        expect(shown.at(-1)).toBe('green');
    });
});

describe('the accent of a page', () => {
    it('is white for a signed-out page, whatever was shown before', () => {
        expect(accentOfProps({ user: null })).toBe('white');
    });

    it("is the signed-in person's own choice", () => {
        expect(accentOfProps({ user: { accent: 'pink' } })).toBe('pink');
    });
});
