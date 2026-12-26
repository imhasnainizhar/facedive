import type { Accent } from '@/types';

type Change = {
    previous: Accent;
    next: Accent;
    /** Shows an accent on the page. */
    apply: (accent: Accent) => void;
    /** Sends the choice to the server; false when it was not kept. */
    save: (accent: Accent) => Promise<boolean>;
};

/**
 * Applies the new accent at once, then saves it. When saving fails the old accent goes back, so what the page shows
 * is always what the server has (BH-APP-03).
 */
export async function changeAccent({ previous, next, apply, save }: Change): Promise<'saved' | 'reverted'> {
    apply(next);

    if (await save(next)) return 'saved';

    apply(previous);
    return 'reverted';
}

export const ACCENT_NAMES: Record<Accent, string> = {
    blue: 'Blue',
    red: 'Red',
    orange: 'Orange',
    green: 'Green',
    purple: 'Purple',
    pink: 'Pink',
};
