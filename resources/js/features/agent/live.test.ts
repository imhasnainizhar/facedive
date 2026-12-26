import { describe, expect, it } from 'vitest';
import type { Outcome } from './api';
import { followTurn } from './live';
import type { Stream } from './live';
import { turn } from './fixtures';
import type { Turn } from '@/types';

/** A stream the test drives, and a clock that only moves when it says so. */
function setup(reads: Turn[]) {
    const streams: (Stream & { say: (turn: Turn) => void; fail: () => void; closed: boolean })[] = [];
    const timers: { run: () => void; ms: number }[] = [];
    const seen: Turn[] = [];
    const pauses: number[] = [];
    const open = () => {
        const handlers: Record<string, (event: Event) => void> = {};
        const stream = {
            closed: false,
            addEventListener: (type: string, handler: (event: Event) => void) => void (handlers[type] = handler),
            close: () => void (stream.closed = true),
            say: (each: Turn) => handlers.turn?.({ data: JSON.stringify(each) } as unknown as Event),
            fail: () => handlers.error?.(new Event('error')),
        };
        streams.push(stream);
        return stream;
    };
    const later = (run: () => void, ms: number) => {
        pauses.push(ms);
        const timer = { run, ms };
        timers.push(timer);
        return () => void timers.splice(timers.indexOf(timer), 1);
    };
    const read = (): Promise<Outcome<Turn | null>> => Promise.resolve({ ok: true, value: reads.shift() ?? null });
    const stop = followTurn({ id: 't1', read, onTurn: (each) => seen.push(each), open, later });
    const tick = async () => {
        timers.shift()?.run();
        await new Promise((resolve) => setTimeout(resolve, 0));
    };
    return { streams, timers, seen, pauses, stop, tick };
}

describe('following a turn', () => {
    it('closes the stream when the turn is no longer running', () => {
        const page = setup([]);
        page.streams[0]?.say(turn({ id: 't1' }));
        page.streams[0]?.say(turn({ id: 't1', status: 'done' }));

        expect(page.seen.map(({ status }) => status)).toEqual(['running', 'done']);
        expect(page.streams[0]?.closed).toBe(true);
    });

    it('reads the chat instead when an event cannot be read as a turn', async () => {
        const page = setup([turn({ id: 't1', status: 'done' })]);
        page.streams[0]?.say({ ...turn({ id: 't1' }), status: 'paused' } as unknown as Turn);
        expect(page.streams[0]?.closed).toBe(true);
        await page.tick();

        expect(page.seen.map(({ status }) => status)).toEqual(['done']);
    });

    it('reads the chat again with growing pauses when it cannot connect, and stops once the turn has ended', async () => {
        const page = setup([turn({ id: 't1' }), turn({ id: 't1' }), turn({ id: 't1', status: 'failed' })]);
        page.streams[0]?.fail();
        await page.tick();
        page.streams[1]?.fail();
        await page.tick();
        page.streams[2]?.fail();
        await page.tick();

        expect(page.seen.map(({ status }) => status)).toEqual(['running', 'running', 'failed']);
        expect(page.streams).toHaveLength(3);
        expect(page.timers).toHaveLength(0);
        expect(page.pauses).toEqual([1000, 2000, 4000]);
    });
});
