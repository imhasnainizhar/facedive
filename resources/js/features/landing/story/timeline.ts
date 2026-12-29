import { smoothstep } from '@/lib/math';
import { STEPS } from './steps';

const HOLD = 1.2;
/** The first and last steps are also read while the stage scrolls in and away, so they hold half as long. */
const END = HOLD / 2;
const MOVE = 1;
const MOVES = STEPS.length - 1;
const LENGTH = 2 * END + (MOVES - 1) * HOLD + MOVES * MOVE;

export function stepAt(t: number): number {
    const at = t * LENGTH - END;
    const step = Math.min(MOVES - 1, Math.max(0, Math.floor(at / (MOVE + HOLD))));
    return step + smoothstep(0, MOVE, at - step * (MOVE + HOLD));
}
