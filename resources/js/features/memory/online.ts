// Tells the server that the app is in use (BR-MEM-03): at most every 10 minutes, only while the page is visible and
// only after the person did something in it, and never with learning off (BR-MEM-14).

import { useEffect } from 'react';
import { memoryApi } from './api';

export const BEAT_MS = 10 * 60_000;

const USE = ['pointerdown', 'keydown', 'wheel', 'touchstart'] as const;

/** When the last call was made, shared by the tabs of one browser. */
export type LastBeat = { read: () => number; write: (at: number) => void };

function lastBeatOf(owner: string): LastBeat {
    const key = `facedive.online.${owner}`;
    let held = 0;
    return {
        read: () => {
            try {
                return Math.max(held, Number(window.localStorage.getItem(key)) || 0);
            } catch {
                return held;
            }
        },
        write: (at) => {
            held = at;
            try {
                window.localStorage.setItem(key, String(at));
            } catch {
                // Storage is switched off: this tab keeps its own time.
            }
        },
    };
}

type BeatOptions = {
    send: () => Promise<unknown>;
    visible: () => boolean;
    last: LastBeat;
    now?: () => number;
};

export function createBeat({ send, visible, last, now = Date.now }: BeatOptions) {
    return {
        /** The person did something in the page. */
        async used(): Promise<void> {
            if (!visible() || now() - last.read() < BEAT_MS) return;
            last.write(now());
            await send();
        },
    };
}

export type Beat = ReturnType<typeof createBeat>;

/** Kept past the page it was made on, for a browser whose storage is switched off. */
let current: { owner: string; beat: Beat } | null = null;

function beatOf(owner: string): Beat {
    if (current?.owner !== owner) {
        current = {
            owner,
            beat: createBeat({
                send: () => memoryApi.noteOnline(),
                visible: () => document.visibilityState === 'visible',
                last: lastBeatOf(owner),
            }),
        };
    }
    return current.beat;
}

/** `owner` is null where nothing is noted: signed out, on the platform, or with learning off. */
export function useOnlineBeat(owner: string | null): void {
    useEffect(() => {
        if (owner === null) return;
        const used = () => void beatOf(owner).used();
        const options = { capture: true, passive: true };
        for (const type of USE) window.addEventListener(type, used, options);
        return () => {
            for (const type of USE) window.removeEventListener(type, used, options);
        };
    }, [owner]);
}
