// The grid scrolls under a drag held near its edge. An edge stays quiet until the pointer has set out for it, so an
// item taken near one can be dragged along it.

const SCROLL_ZONE_PX = 40;
const MAX_SCROLL_PX_PER_FRAME = 14;
/** More than a hand drifts while it drags the other way. */
const SET_OUT_PX = 12;

/** One axis since the grab: how far the pointer has been each way, and which edges it has set out for. */
export type Toward = { low: number; high: number; start: boolean; end: boolean };

export const grabbedAt = (at: number): Toward => ({ low: at, high: at, start: false, end: false });

export function headed(toward: Toward, at: number): Toward {
    const low = Math.min(toward.low, at);
    const high = Math.max(toward.high, at);
    return { low, high, start: toward.start || high - at >= SET_OUT_PX, end: toward.end || at - low >= SET_OUT_PX };
}

/** How far to scroll this frame with the pointer at `at` in a box from `start` to `end`; negative is back. */
export function edgeScrollStep(at: number, toward: Toward, start: number, end: number): number {
    const zone = SCROLL_ZONE_PX;
    const into =
        toward.start && at < start + zone ? at - start - zone : toward.end && at > end - zone ? at - end + zone : 0;
    return Math.round((Math.max(-zone, Math.min(zone, into)) / zone) * MAX_SCROLL_PX_PER_FRAME);
}
