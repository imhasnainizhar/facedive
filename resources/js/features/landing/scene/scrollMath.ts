import { clamp } from '@/lib/math';

export const SCROLL_TUNING = {
    /** A wheel delta up to this many pixels moves the page 1:1. */
    PASS_PX: 40,
    /** Past PASS_PX, how quickly more wheel stops buying more page. Larger is looser. */
    SOFT_PX: 60,
    /** Pixels in one line, for wheels that report lines. */
    LINE_PX: 32,
    /** Fastest the wheel moves the page, in viewport heights a second. */
    TOP_SPEED: 1.2,
    /** Furthest the page may be behind the wheel, in viewport heights: what keeps gliding once it stops. */
    MAX_LEAD: 0.25,
    /** Seconds in which the page covers about 63% of what is left to glide. */
    GLIDE_SECONDS: 0.07,
    /** Seconds in which a scene covers about 63% of what it is behind the page. */
    FOLLOW_SECONDS: 0.12,
    /** Fastest a scene plays, in shares of its whole scroll range a second. */
    FOLLOW_TOP_SPEED: 0.8,
} as const;

export function compress(delta: number): number {
    const { PASS_PX, SOFT_PX } = SCROLL_TUNING;
    const size = Math.abs(delta);

    return size <= PASS_PX ? delta : Math.sign(delta) * (PASS_PX + SOFT_PX * Math.log1p((size - PASS_PX) / SOFT_PX));
}

/** Where the page should head after one more wheel delta. A change of direction drops what was still to come. */
export function aim(position: number, goal: number, delta: number, maxLead: number): number {
    const from = (goal - position) * delta < 0 ? position : goal;

    return clamp(from + delta, position - maxLead, position + maxLead);
}

export function follow(
    value: number,
    target: number,
    seconds: number,
    { ease, topSpeed = Number.MAX_VALUE, arrive }: { ease: number; topSpeed?: number; arrive: number },
): number {
    const left = target - value;
    const most = topSpeed * seconds;
    const step = clamp(left * (1 - Math.exp(-seconds / ease)), -most, most);

    return Math.abs(left - step) <= arrive ? target : value + step;
}

/** Wheel events closer than this belong to one gesture. */
const GESTURE_GAP_MS = 150;
/** Travel after which a gesture's axis is settled: its first pixels are too noisy to tell. */
const AXIS_PX = 10;

export type WheelGesture = { x: number; y: number; at: number };

export function wheelGesture(
    previous: WheelGesture | null,
    { deltaX, deltaY, timeStamp }: { deltaX: number; deltaY: number; timeStamp: number },
): WheelGesture {
    const { x, y } = previous && timeStamp - previous.at < GESTURE_GAP_MS ? previous : { x: 0, y: 0 };

    return x + y >= AXIS_PX
        ? { x, y, at: timeStamp }
        : { x: x + Math.abs(deltaX), y: y + Math.abs(deltaY), at: timeStamp };
}

export const isSideways = ({ x, y }: WheelGesture): boolean => x > y;
