import type { Accent } from '@/types';

type Change = {
    previous: Accent;
    next: Accent;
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
    white: 'White',
    blue: 'Blue',
    red: 'Red',
    orange: 'Orange',
    green: 'Green',
    purple: 'Purple',
    pink: 'Pink',
};

let generation = 0;

/** The signed-in person changed: pickers made for the one before send nothing more and leave the page alone. */
export function endAccentPickers(): void {
    generation += 1;
}

type Picker = {
    initial: Accent;
    apply: (accent: Accent) => void;
    save: (accent: Accent) => Promise<boolean>;
};

/**
 * Picks that come faster than the server answers. One save is in flight at a time, in the order picked; a pick that
 * another one has replaced before its turn is never sent, and the outcome of any but the latest pick does not touch
 * the page. What the page shows ends as the latest pick the server kept, or the last accent it did keep.
 */
export function accentPicker({ initial, apply, save }: Picker) {
    const born = generation;
    const ended = () => generation !== born;
    let confirmed = initial;
    let latest = initial;
    let turn: Promise<unknown> = Promise.resolve();

    async function settle(next: Accent): Promise<'saved' | 'reverted' | 'superseded'> {
        if (next !== latest || ended()) return 'superseded';

        const outcome = await changeAccent({
            previous: confirmed,
            next,
            apply: (accent) => {
                if (next === latest && !ended()) apply(accent);
            },
            save,
        });

        if (ended()) return 'superseded';
        if (outcome === 'saved') {
            confirmed = next;
            // A reload that was under way when this was picked can have put an older accent on the page since.
            if (next === latest) apply(next);
            return 'saved';
        }
        if (next !== latest) return 'superseded';
        latest = confirmed;
        return 'reverted';
    }

    return {
        /** The accent the server has. */
        get confirmed(): Accent {
            return confirmed;
        },
        pick(next: Accent): Promise<'saved' | 'reverted' | 'superseded'> {
            if (next === latest || ended()) return Promise.resolve('superseded');
            latest = next;
            apply(next);
            const result = turn.then(() => settle(next));
            turn = result;
            return result;
        },
    };
}
