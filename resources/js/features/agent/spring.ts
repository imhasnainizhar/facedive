import { clamp } from '@/lib/math';
import { clampBox, moveBox } from './geometry';
import type { Area, Box } from './geometry';

/** Radians a second: at rest within about half a second. */
const STIFFNESS = 18;
/** The furthest the window can be pulled past an edge. */
const GIVE = 32;
/** How many seconds of the release speed a throw carries. */
const CARRY = 0.1;
/** Pixels a second; with the stiffness above, a throw into an edge passes it by at most 25px. */
const TOP_SPEED = 1200;

export type Spring = { offset: number; speed: number };

export function step({ offset, speed }: Spring, seconds: number): Spring {
    const pull = speed + STIFFNESS * offset;
    const decay = Math.exp(-STIFFNESS * seconds);
    return { offset: (offset + pull * seconds) * decay, speed: (speed - STIFFNESS * pull * seconds) * decay };
}

export const resting = ({ offset, speed }: Spring): boolean => Math.abs(offset) < 0.5 && Math.abs(speed) < 10;

export function resist(past: number): number {
    return (GIVE * past) / (GIVE * 2 + Math.abs(past));
}

export type Sample = { t: number; x: number; y: number };
export type Speed = { x: number; y: number };

/** The pointer's speed over its last tenth of a second; none when it was held still before letting go. */
export function releaseSpeed(samples: readonly Sample[], now: number): Speed {
    const recent = samples.filter(({ t }) => now - t <= 100);
    const first = recent[0];
    const last = recent.at(-1);
    if (first === undefined || last === undefined || last.t <= first.t) return { x: 0, y: 0 };
    const rate = (distance: number) => clamp((distance / (last.t - first.t)) * 1000, -TOP_SPEED, TOP_SPEED);
    return { x: rate(last.x - first.x), y: rate(last.y - first.y) };
}

/** Where a window let go at `at` ends up, and the speed it sets off with. Past an edge it only springs back. */
export function throwBox(at: Box, speed: Speed, area: Area): { box: Box; speed: Speed } {
    const inside = clampBox(at, area);
    const x = inside.right === at.right ? speed.x : 0;
    const y = inside.bottom === at.bottom ? speed.y : 0;
    return { box: moveBox(at, x * CARRY, y * CARRY, area), speed: { x, y } };
}
