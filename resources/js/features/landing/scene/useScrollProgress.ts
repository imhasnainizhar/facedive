import { useEffect, useRef, type RefObject } from 'react';
import { clamp } from '@/lib/math';
import { useReducedMotion } from '@/lib/motion';
import { follow, SCROLL_TUNING } from './scrollMath';

const FOLLOWER = {
    ease: SCROLL_TUNING.FOLLOW_SECONDS,
    topSpeed: SCROLL_TUNING.FOLLOW_TOP_SPEED,
    arrive: 0.0005,
};

type Track = {
    ref: RefObject<Element | null>;
    emit: (p: number) => void;
    value: number | null;
};

const tracks = new Set<Track>();
let frame = 0;
let last = 0;
let observer: ResizeObserver | null = null;

function measure(element: Element): { target: number; onScreen: boolean } {
    const { top, bottom, height } = element.getBoundingClientRect();
    const view = window.innerHeight;
    const span = view + height;

    return {
        target: span > 0 ? clamp((view - top) / span, 0, 1) : 0,
        onScreen: bottom > 0 && top < view,
    };
}

function tick(now: number): void {
    // A tab coming back must not count the time it was away as one frame.
    const seconds = last ? Math.min(0.1, (now - last) / 1000) : 1 / 60;
    let moving = false;

    // Read every box before any callback writes styles, so one frame costs one layout.
    const reads = [...tracks].flatMap((track) => (track.ref.current ? [{ track, ...measure(track.ref.current) }] : []));

    for (const { track, target, onScreen } of reads) {
        const from = track.value;
        // Nobody sees an off-screen scene catch up, so it is simply there.
        const next = from === null || !onScreen ? target : follow(from, target, seconds, FOLLOWER);

        moving ||= next !== target;

        if (next !== from) {
            track.value = next;
            track.emit(next);
        }
    }

    last = moving ? now : 0;
    frame = moving ? requestAnimationFrame(tick) : 0;
}

function wake(): void {
    frame ||= requestAnimationFrame(tick);
}

function subscribe(track: Track): () => void {
    if (tracks.size === 0) {
        window.addEventListener('scroll', wake, { passive: true, capture: true });
        window.addEventListener('resize', wake, { passive: true });
        observer = new ResizeObserver(wake);
        observer.observe(document.body);
    }

    tracks.add(track);
    wake();

    return () => {
        tracks.delete(track);

        if (tracks.size === 0) {
            window.removeEventListener('scroll', wake, { capture: true });
            window.removeEventListener('resize', wake);
            observer?.disconnect();
            observer = null;
            cancelAnimationFrame(frame);
            frame = 0;
            last = 0;
        }
    };
}

export function useScrollProgress(ref: RefObject<Element | null>, onProgress: (p: number) => void): void {
    const reduced = useReducedMotion();
    const callback = useRef(onProgress);
    const sentStill = useRef(false);

    useEffect(() => {
        callback.current = onProgress;
    });

    useEffect(() => {
        if (reduced) {
            if (!sentStill.current) {
                sentStill.current = true;
                callback.current(0.5);
            }

            return;
        }

        sentStill.current = false;

        return subscribe({ ref, emit: (p) => callback.current(p), value: null });
    }, [ref, reduced]);
}
