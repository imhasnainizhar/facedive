// Tells the server that the app is in use (BR-MEM-03): at most every 10 minutes, only while the page is visible and
// only after the person did something in it, and never with learning off (BR-MEM-14).

import { useEffect } from 'react';
import { memoryApi } from './api';
import { loadMemorySettings } from './settings';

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
    /** Whether the person lets Facedive learn; null when that could not be read. */
    readLearns: () => Promise<boolean | null>;
    send: () => Promise<unknown>;
    visible: () => boolean;
    last: LastBeat;
    now?: () => number;
};

export function createBeat({ readLearns, send, visible, last, now = Date.now }: BeatOptions) {
    let learns: boolean | null = null;
    let readAt = -Infinity;
    let busy = false;
    let ended = false;
    const due = () => visible() && now() - last.read() >= BEAT_MS;

    return {
        /** The person did something in the page. */
        async used(): Promise<void> {
            if (ended || busy || learns === false || !due()) return;
            busy = true;
            if (learns === null && now() - readAt >= BEAT_MS) {
                readAt = now();
                const read = await readLearns();
                // A switch pressed while this was on its way is newer.
                learns ??= read;
            }
            if (!ended && learns === true && due()) {
                last.write(now());
                await send();
            }
            busy = false;
        },
        setLearns: (now: boolean) => {
            learns = now;
        },
        end: () => {
            ended = true;
        },
    };
}

export type Beat = ReturnType<typeof createBeat>;

let current: { owner: string; beat: Beat } | null = null;
let version: string | null = null;

function beatOf(owner: string): Beat {
    if (current?.owner !== owner) {
        current?.beat.end();
        current = {
            owner,
            beat: createBeat({
                readLearns: async () => {
                    const read = await loadMemorySettings(version);
                    return read.ok ? read.body.learns : null;
                },
                send: () => memoryApi.noteOnline(),
                visible: () => document.visibilityState === 'visible',
                last: lastBeatOf(owner),
            }),
        };
    }
    return current.beat;
}

/** The switch in Settings was read or saved. */
export const noteLearns = (owner: string, learns: boolean): void => beatOf(owner).setLearns(learns);

export function closeBeat(): void {
    current?.beat.end();
    current = null;
}

/** `owner` is null where nothing is learned: signed out, or on the platform. */
export function useOnlineBeat(owner: string | null, assetVersion: string | null): void {
    useEffect(() => {
        if (owner === null) return;
        version = assetVersion;
        const used = () => void beatOf(owner).used();
        const options = { capture: true, passive: true };
        for (const type of USE) window.addEventListener(type, used, options);
        return () => {
            for (const type of USE) window.removeEventListener(type, used, options);
        };
    }, [owner, assetVersion]);
}
