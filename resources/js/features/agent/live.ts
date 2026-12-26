// One running turn, followed until it ends: the server sends the whole turn again and again (docs/architecture/agent.md).
// When the stream cannot be had, the chat is read again after growing pauses, until the turn is no longer running.

import { isTurn, GONE } from './api';
import type { Outcome } from './api';
import type { Turn } from '@/types';

/** The part of an EventSource that is used, so a test can stand in for it. */
export type Stream = {
    addEventListener: (type: 'turn' | 'error', listener: (event: Event) => void) => void;
    close: () => void;
};

export const PAUSES_MS: readonly number[] = [1000, 2000, 4000, 8000, 15000];

export type Follow = {
    id: string;
    /** The turn as the server holds it now; null when it is gone. */
    read: () => Promise<Outcome<Turn | null>>;
    onTurn: (turn: Turn) => void;
    open?: (url: string) => Stream;
    pausesMs?: readonly number[];
    /** Runs `run` after `ms`; returns how to cancel it. */
    later?: (run: () => void, ms: number) => () => void;
};

function defer(run: () => void, ms: number): () => void {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
}

function turnOf(event: Event): Turn | null {
    if (!('data' in event) || typeof event.data !== 'string') return null;
    try {
        const parsed: unknown = JSON.parse(event.data);
        return isTurn(parsed) ? parsed : null;
    } catch {
        return null;
    }
}

/** Follows the turn until it ends. The returned function ends it sooner. */
export function followTurn({
    id,
    read,
    onTurn,
    open = (url) => new EventSource(url),
    pausesMs = PAUSES_MS,
    later = defer,
}: Follow): () => void {
    let ended = false;
    let stream: Stream | null = null;
    let cancel: () => void = () => {};
    let failures = 0;

    function end() {
        ended = true;
        stream?.close();
        stream = null;
        cancel();
    }

    function see(turn: Turn) {
        if (ended) return;
        if (turn.status !== 'running') end();
        onTurn(turn);
    }

    function connect() {
        const mine = open(`/agent/turns/${id}/events`);
        stream = mine;
        function fallBack() {
            if (stream !== mine) return;
            mine.close();
            stream = null;
            readLater();
        }
        mine.addEventListener('turn', (event) => {
            if (stream !== mine) return;
            const turn = turnOf(event);
            if (turn === null) return fallBack();
            failures = 0;
            see(turn);
        });
        mine.addEventListener('error', fallBack);
    }

    function readLater() {
        // Once the pauses run out the last one repeats.
        const pause = pausesMs[Math.min(failures, pausesMs.length - 1)] ?? 0;
        failures += 1;
        cancel = later(async () => {
            const result = await read();
            if (ended) return;
            if (!result.ok) return result.code === GONE ? end() : readLater();
            if (result.value === null) return end();
            see(result.value);
            if (!ended) connect();
        }, pause);
    }

    connect();
    return end;
}
