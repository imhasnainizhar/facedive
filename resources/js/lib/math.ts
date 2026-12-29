/** `min` wins when the two bounds cross. */
export const clamp = (value: number, min: number, max: number): number => Math.max(min, Math.min(value, max));

/** How far `value` is through the stretch from `from` to `to`, 0 to 1, eased at both ends. */
export function smoothstep(from: number, to: number, value: number): number {
    const t = clamp((value - from) / (to - from), 0, 1);
    return t * t * (3 - 2 * t);
}
