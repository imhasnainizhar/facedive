import { describe, expect, it } from 'vitest';
import { aim, compress, follow, isSideways, SCROLL_TUNING, wheelGesture, type WheelGesture } from './scrollMath';

const options = { ease: 0.07, topSpeed: 960, arrive: 1 };

/** Runs the follower at a frame rate; returns the frames it took and the fastest it went. */
function glide(from: number, to: number, fps: number) {
    let value = from;
    let fastest = 0;
    let frames = 0;

    for (; value !== to && frames < fps * 10; frames++) {
        const next = follow(value, to, 1 / fps, options);
        fastest = Math.max(fastest, Math.abs(next - value) * fps);
        value = next;
    }

    return { value, fastest, seconds: frames / fps };
}

describe('the feel of scrolling', () => {
    it('passes a small wheel delta through untouched, both ways', () => {
        expect([compress(1), compress(-24), compress(SCROLL_TUNING.PASS_PX)]).toEqual([1, -24, 40]);
    });

    it('holds a large delta back but never makes more wheel move the page less', () => {
        const moved = [41, 100, 400, 2000].map(compress);

        expect(moved).toEqual([...moved].sort((a, b) => a - b));
        expect(new Set(moved).size).toBe(4);
        expect(compress(400)).toBeLessThan(200);
        expect(compress(-400)).toBe(-compress(400));
    });

    it('turns round at once when the wheel does, and never runs far ahead', () => {
        expect(aim(500, 700, -30, 200)).toBe(470);
        expect(aim(500, 690, 80, 200)).toBe(700);
    });

    it.each([30, 60, 144])('arrives without passing the top speed at %i frames a second', (fps) => {
        const { value, fastest, seconds } = glide(0, 2000, fps);

        expect(value).toBe(2000);
        expect(fastest).toBeLessThanOrEqual(options.topSpeed + 1);
        expect(seconds).toBeGreaterThan(2000 / options.topSpeed);
        expect(seconds).toBeLessThan(2.8);
    });
});

/** What each wheel event of a stream, 16ms apart unless given, is taken to be. */
function axes(events: readonly [number, number, number?][]): boolean[] {
    let gesture: WheelGesture | null = null;
    let timeStamp = 0;

    return events.map(([deltaX, deltaY, gap = 16]) => {
        timeStamp += gap;
        gesture = wheelGesture(gesture, { deltaX, deltaY, timeStamp });

        return isSideways(gesture);
    });
}

describe('the axis of a wheel gesture', () => {
    it('stays vertical through a flick that wanders sideways', () => {
        expect(
            axes([
                [2, 40],
                [30, 10],
                [50, 20],
                [0, 8],
            ]),
        ).toEqual([false, false, false, false]);
    });

    it('stays sideways through a sideways scroll that wanders down', () => {
        expect(
            axes([
                [40, 4],
                [10, 30],
                [60, 5],
            ]),
        ).toEqual([true, true, true]);
    });

    it('is not fixed by the first stray pixel of a flick', () => {
        expect(
            axes([
                [1, 0],
                [1, 6],
                [2, 30],
                [40, 5],
            ]).slice(1),
        ).toEqual([false, false, false]);
    });

    it('is decided afresh after a pause', () => {
        expect(
            axes([
                [0, 100],
                [100, 0, 400],
            ]),
        ).toEqual([false, true]);
    });
});
