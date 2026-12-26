import { useSyncExternalStore } from 'react';

const QUERY = '(max-width: 559px)';

function subscribe(onChange: () => void): () => void {
    const list = window.matchMedia(QUERY);
    list.addEventListener('change', onChange);
    return () => list.removeEventListener('change', onChange);
}

/** True on a phone-width screen, where the landing pictures show three days instead of seven. */
export function useNarrow(): boolean {
    return useSyncExternalStore(
        subscribe,
        () => window.matchMedia(QUERY).matches,
        () => false,
    );
}
