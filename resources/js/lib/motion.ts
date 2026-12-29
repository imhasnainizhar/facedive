import { useSyncExternalStore } from 'react';

const REDUCED = '(prefers-reduced-motion: reduce)';

export const prefersReducedMotion = (): boolean => window.matchMedia(REDUCED).matches;

function subscribe(changed: () => void): () => void {
    const list = window.matchMedia(REDUCED);
    list.addEventListener('change', changed);
    return () => list.removeEventListener('change', changed);
}

/** False where there is no window to ask, as when the server draws the page. */
export function useReducedMotion(): boolean {
    return useSyncExternalStore(subscribe, prefersReducedMotion, () => false);
}
