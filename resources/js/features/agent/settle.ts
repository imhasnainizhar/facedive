// Translate and scale only, on top of where the layout puts it, so the layout position is written once, at the end.

import type { RefObject } from 'react';
import { prefersReducedMotion } from '@/lib/motion';
import { clamp } from '@/lib/math';
import type { Rect } from './geometry';
import { resting, step } from './spring';
import type { Speed } from './spring';

/** Where the layout puts an element, whatever it is drawn at. */
export function layoutOf(element: HTMLElement): Rect {
    return {
        left: element.offsetLeft,
        top: element.offsetTop,
        width: element.offsetWidth,
        height: element.offsetHeight,
    };
}

const AXES = ['x', 'y', 'w', 'h'] as const;
/** How far the drawn window is from its layout: left, top, width, height. */
type Offset = Record<(typeof AXES)[number], number>;

const none = (): Offset => ({ x: 0, y: 0, w: 0, h: 0 });

export function createSettle(panel: RefObject<HTMLElement | null>) {
    let offset = none();
    let speed = none();
    /** A hand has the position; only the size still springs. */
    let held = false;
    let frame = 0;
    let before = 0;
    let pending: { from: Rect; speed: Speed } | null = null;

    function paint() {
        const element = panel.current;
        if (element === null) return;
        const { x, y, w, h } = offset;
        const sized = w !== 0 || h !== 0;
        element.style.translate = x !== 0 || y !== 0 ? `${x}px ${y}px` : '';
        element.style.scale = sized ? `${1 + w / element.offsetWidth} ${1 + h / element.offsetHeight}` : '';
        element.style.transformOrigin = sized ? '0 0' : '';
    }

    function tick(now: number) {
        const seconds = clamp((now - before) / 1000, 0, 0.064);
        before = now;
        let moving = false;
        for (const axis of held ? AXES.slice(2) : AXES) {
            const next = step({ offset: offset[axis], speed: speed[axis] }, seconds);
            const rest = resting(next);
            offset[axis] = rest ? 0 : next.offset;
            speed[axis] = rest ? 0 : next.speed;
            moving ||= !rest;
        }
        paint();
        frame = moving ? requestAnimationFrame(tick) : 0;
    }

    function run() {
        if (frame !== 0) return;
        before = performance.now();
        frame = requestAnimationFrame(tick);
    }

    function halt() {
        cancelAnimationFrame(frame);
        frame = 0;
        offset = none();
        speed = none();
        held = false;
        pending = null;
        paint();
    }

    function release() {
        held = false;
        run();
    }

    return {
        halt,
        release,
        moving: () => AXES.some((axis) => offset[axis] !== 0),
        visible(element: HTMLElement): Rect {
            const layout = layoutOf(element);
            const { x, y, w, h } = offset;
            return {
                left: layout.left + x,
                top: layout.top + y,
                width: layout.width + w,
                height: layout.height + h,
            };
        },
        hold() {
            held = true;
            speed.x = 0;
            speed.y = 0;
        },
        follow(x: number, y: number) {
            offset.x = x;
            offset.y = y;
            paint();
        },
        springAfterLayout(from: Rect, at: Speed = { x: 0, y: 0 }) {
            pending = { from, speed: at };
        },
        land() {
            const element = panel.current;
            if (pending === null || element === null) return;
            if (prefersReducedMotion()) return halt();
            const { from } = pending;
            const to = layoutOf(element);
            offset = {
                x: from.left - to.left,
                y: from.top - to.top,
                w: from.width - to.width,
                h: from.height - to.height,
            };
            speed = { ...pending.speed, w: 0, h: 0 };
            pending = null;
            held = false;
            paint();
            run();
        },
        /** The window is closing: a change of size would fight the morph, a change of place rides along with it. */
        leave() {
            if (offset.w !== 0 || offset.h !== 0) halt();
            else release();
        },
    };
}
