import { describe, expect, it } from 'vitest';
import { isReady, withKeyChange } from './aiApi';
import type { AiState, KeyChange } from './aiApi';

const none: AiState = { localServer: false, providers: [] };
const saved = (id: 'anthropic' | 'openai'): KeyChange => ({
    provider: { id, connected: true, lastFour: '1234' },
    model: null,
});

describe('two keys saved while the first is still being checked', () => {
    it('keeps both, and the agent is ready from the list that holds both', () => {
        // Each save answers on its own, so the second must build on what the first left, not on what it started from.
        const both = [saved('anthropic'), saved('openai')].reduce(withKeyChange, none);

        expect(both.providers.map(({ id, connected }) => [id, connected])).toEqual([
            ['anthropic', true],
            ['openai', true],
        ]);
        expect(isReady(both)).toBe(true);
        expect(
            isReady(
                withKeyChange(both, { provider: { id: 'anthropic', connected: false, lastFour: null }, model: null }),
            ),
        ).toBe(true);
    });
});
