// When the props now arriving were asked for, on the same count as the server's answers to changes. Props asked for
// before a change was saved may not have it, however late they arrive.

import { router } from '@inertiajs/react';

let count = 0;
let goingBack = false;
const underWay = new Map<string, number>();

export function tick(): number {
    count += 1;
    return count;
}

/** 0 when the props come from the browser's history: every change made since the app loaded is newer. */
export function propsAskedAt(): number {
    return goingBack || underWay.size === 0 ? 0 : Math.min(...underWay.values());
}

if (typeof window !== 'undefined') {
    window.addEventListener('popstate', () => {
        goingBack = true;
    });
    router.on('navigate', () => {
        goingBack = false;
    });
    router.on('start', ({ detail: { visit } }) => {
        goingBack = false;
        underWay.set(visit.id, tick());
    });
    router.on('finish', ({ detail: { visit } }) => {
        underWay.delete(visit.id);
    });
}
