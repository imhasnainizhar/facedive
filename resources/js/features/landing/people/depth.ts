import { clamp, smoothstep } from '@/lib/math';
import { mix, paint } from '../motion';

/** Shares of a scene's stretch: it fades in or out over `FADE` and has finished what it does by `BUILT`. */
const FADE = 0.12;
const BUILT = 0.4;
/** The first scene starts while it is still scrolling into view. */
const EARLY = -0.4;

/**
 * The opacity of scene `i` at `t` (0 to 1 while pinned). Each fade stays inside its own stretch,
 * so one scene is gone before the next appears.
 */
export function shownAt(t: number, count: number, i: number): number {
    const local = t * count - i;
    const entered = i === 0 ? 1 : smoothstep(0, FADE, local);
    const left = i === count - 1 ? 0 : smoothstep(1 - FADE, 1, local);
    return entered * (1 - left);
}

/** How far scene `i` has got with what it does, 0 to 1. */
export function doneAt(t: number, count: number, i: number): number {
    const from = i === 0 ? EARLY : 0;
    return clamp((t * count - i - from) / (BUILT - from), 0, 1);
}

export type SceneParts = ReturnType<typeof findParts>;

export function findParts(scene: HTMLElement) {
    const all = (selector: string) => [...scene.querySelectorAll<HTMLElement>(selector)];
    const point = (value = '') => {
        const [x = 0, y = 0] = value.split(',').map(Number);
        return { x, y };
    };

    return {
        scene,
        boards: all('[data-board]'),
        layers: all('[data-depth]').map((element) => ({ element, depth: Number(element.dataset.depth) })),
        // A piece flies in from `data-from="x,y"` once the scene reaches `data-at`.
        pieces: all('[data-from]').map((element) => ({
            element,
            from: point(element.dataset.from),
            at: Number(element.dataset.at),
        })),
        // A face shows from `data-on` until `data-off`.
        faces: all('[data-on]').map((element) => ({
            element,
            on: Number(element.dataset.on),
            off: Number(element.dataset.off),
        })),
        sweeps: all('[data-sweep]').map((element) => ({ element, by: Number(element.dataset.sweep) })),
    };
}

export function paintScene(parts: SceneParts, t: number, count: number, i: number): void {
    const { scene } = parts;
    const shown = shownAt(t, count, i);
    const away = (1 - shown) * (t * count - i < 0.5 ? 1 : -1);

    paint(scene, shown === 1 ? '' : `translate3d(0, ${48 * away}px, ${-220 * (1 - shown)}px)`, shown);
    // Opacity alone hides a scene, so find in page and screen readers keep its words.
    scene.style.pointerEvents = shown < 0.5 ? 'none' : 'auto';
    if (shown === 0) return;

    const done = doneAt(t, count, i);
    const left = 1 - smoothstep(0, 1, done);

    // Everything comes to rest square to the page, so a finished scene is sharp.
    for (const board of parts.boards) paint(board, left ? `rotateY(${7 * left}deg) rotateX(${2 * left}deg)` : '');
    for (const { element, depth } of parts.layers) {
        paint(element, left ? `translateX(${depth * left}px) scale(${mix(1, 1 + Math.abs(depth) / 1600, done)})` : '');
    }
    for (const { element, from, at } of parts.pieces) {
        const a = smoothstep(at, at + 0.25, done);
        paint(element, a === 1 ? '' : `translate(${from.x * (1 - a)}px, ${from.y * (1 - a)}px)`, a);
    }
    for (const { element, on, off } of parts.faces) element.style.opacity = done >= on && done < off ? '1' : '0';
    for (const { element, by } of parts.sweeps) paint(element, `translateX(${by * done}px)`);
}
