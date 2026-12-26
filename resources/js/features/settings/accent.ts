import type { Accent } from '@/types';

export const ACCENTS: readonly Accent[] = ['blue', 'red', 'orange', 'green', 'purple', 'pink'];

export function isAccent(value: unknown): value is Accent {
    return ACCENTS.some((accent) => accent === value);
}

/** Signed-out pages are always Blue (BH-APP-04); a signed-in person gets the accent they picked. */
export function accentOfProps(props: Record<string, unknown>): Accent {
    const user = props.user;

    if (typeof user === 'object' && user !== null && 'accent' in user && isAccent(user.accent)) {
        return user.accent;
    }

    return 'blue';
}

export function applyAccent(accent: Accent): void {
    document.documentElement.dataset.accent = accent;
}
