import type { RefObject } from 'react';
import { HOUR_PX } from './blocks';
import { MINUTES_PER_DAY } from './dates';
import { canMove, dropped, isSame, subjectOf } from './drag';
import type { Area, Find, Grab, Spot, Subject, Target } from './drag';
import { edgeScrollStep, grabbedAt, headed } from './edgeScroll';
import type { DayColumn } from './placement';
import { selectedRange } from './select';
import type { Range } from './select';

const SLOP_PX = 4;

export type Dragging = { subject: Subject; mode: Grab['mode'] };

export type Options = {
    /** The box that scrolls, the part of it that stays on top, and the hours of all the days. */
    scroller: RefObject<HTMLDivElement | null>;
    header: RefObject<HTMLDivElement | null>;
    hours: RefObject<HTMLDivElement | null>;
    columns: readonly DayColumn[];
    find: Find;
    timeZone: string;
};

export type Gesture = {
    pen: boolean;
    /** Puts the item back, or drops the selection. The release that follows is still waited for, so that it does not count as a press. */
    cancel: () => void;
    stop: () => void;
};

/** The click that follows a drag is not a press on whatever is under the pointer. */
function swallowClick() {
    const swallow = (event: MouseEvent) => {
        event.preventDefault();
        event.stopPropagation();
    };
    window.addEventListener('click', swallow, true);
    window.setTimeout(() => window.removeEventListener('click', swallow, true), 0);
}

function targetAt({ columns, header, hours }: Options, x: number, y: number, from: Area): Target | null {
    const grid = hours.current?.getBoundingClientRect();
    const top = header.current?.getBoundingClientRect().bottom;
    if (grid === undefined || top === undefined) return null;
    const index = Math.floor((x - grid.left) / (grid.width / columns.length));
    const column = columns[Math.max(0, Math.min(columns.length - 1, index))];
    if (column === undefined) return null;
    // What was taken up in the hours stays below the days, never at a time hidden behind them.
    const below = from === 'hours' ? Math.max(y, top) : y;
    const minute = Math.max(0, Math.min(MINUTES_PER_DAY, ((below - grid.top) / HOUR_PX) * 60));
    return { date: column.date, minute, over: y < top ? 'row' : 'hours' };
}

/** What a press on `element` takes up; null when that does not move. */
export function grabbed(options: Options, element: Element, x: number, y: number): Grab | null {
    const key = element.closest<HTMLElement>('[data-grab]')?.dataset.grab;
    if (key === undefined || element.closest('[data-no-grab]') !== null) return null;
    for (const { allDay, placed } of options.columns) {
        const inRow = allDay.find((item) => item.key === key);
        const item = inRow ?? placed.find((each) => each.key === key);
        if (item === undefined) continue;
        const subject = subjectOf(item, options.find);
        const from: Area = inRow === undefined ? 'hours' : 'row';
        const at = targetAt(options, x, y, from);
        if (subject === null || at === null || !canMove(subject)) return null;
        const mode = element.closest('[data-edge]') === null ? 'move' : 'resize';
        return { subject, mode, from, at: { date: at.date, minute: at.minute } };
    }
    return null;
}

export function pressedSlot(options: Options, element: Element, x: number, y: number): Spot | null {
    const date = element.closest<HTMLElement>('[data-slot]')?.dataset.slot;
    const at = targetAt(options, x, y, 'hours');
    return date === undefined || at === null ? null : { date, minute: at.minute };
}

/** What is shown with the pointer at a place; `shown` itself when that has not changed. */
type Follow<T> = (x: number, y: number, shown: T) => T;

/** The item as it would land. The options are asked for anew: the week may be drawn anew while the pointer is down. */
export const itemAt =
    (grab: Grab, options: () => Options): Follow<Subject> =>
    (x, y, shown) => {
        const to = targetAt(options(), x, y, grab.from);
        if (to === null) return shown;
        const next = dropped(grab, to, options().timeZone);
        return isSame(shown, next) ? shown : next;
    };

export const rangeAt =
    (anchor: Spot, options: () => Options): Follow<Range> =>
    (x, y, shown) => {
        const to = targetAt(options(), x, y, 'hours');
        if (to === null) return shown;
        const next = selectedRange(anchor, to.minute);
        const same = next.startMinute === shown.startMinute && next.durationMinutes === shown.durationMinutes;
        return same ? shown : next;
    };

type Press = { pointerId: number; pointerType: string; clientX: number; clientY: number };

export function startDrag<T>({
    first,
    at,
    press: { pointerId, pointerType, clientX, clientY },
    area,
    options,
    onShow,
    onDrop,
    onStop,
}: {
    first: T;
    at: Follow<T>;
    press: Press;
    area: HTMLDivElement;
    options: () => Options;
    onShow: (shown: T | null) => void;
    /** `boxes` are where the item was drawn when it was let go. */
    onDrop: (shown: T, boxes: DOMRect[]) => void;
    onStop: () => void;
}): Gesture {
    let x = clientX;
    let y = clientY;
    let across = grabbedAt(x);
    let down = grabbedAt(y);
    let phase: 'pressed' | 'dragging' | 'cancelled' = 'pressed';
    let shown = first;
    let frame = 0;

    function follow() {
        if (phase !== 'dragging') return;
        const next = at(x, y, shown);
        if (next === shown) return;
        shown = next;
        onShow(next);
    }

    function scroll() {
        const { header, hours } = options();
        const top = header.current?.getBoundingClientRect().bottom;
        if (phase === 'dragging' && top !== undefined) {
            const edges = area.getBoundingClientRect();
            const gutter = hours.current?.offsetLeft ?? 0;
            area.scrollBy(
                edgeScrollStep(x, across, edges.left + gutter, edges.right),
                // Over the day heads nothing is being given a time.
                y < top ? 0 : edgeScrollStep(y, down, top, edges.bottom),
            );
        }
        frame = window.requestAnimationFrame(scroll);
    }

    function move(event: PointerEvent) {
        if (event.pointerId !== pointerId) return;
        // The release was never heard.
        if (event.buttons === 0) return stop();
        x = event.clientX;
        y = event.clientY;
        across = headed(across, x);
        down = headed(down, y);
        if (phase === 'pressed') {
            if (Math.hypot(x - clientX, y - clientY) < SLOP_PX) return;
            phase = 'dragging';
            area.setPointerCapture(pointerId);
            // By the wheel, the trackpad or the edges: what is under a still pointer changes.
            area.addEventListener('scroll', follow);
            onShow(shown);
            frame = window.requestAnimationFrame(scroll);
        }
        follow();
    }

    /** What is dropped is what was last shown, not worked out again at the release. */
    function release(event: PointerEvent) {
        if (event.pointerId !== pointerId) return;
        if (phase === 'pressed') return stop();
        swallowClick();
        const boxes = [...area.querySelectorAll('[data-ghost]')].map((ghost) => ghost.getBoundingClientRect());
        const landed = phase === 'dragging';
        stop();
        if (landed) onDrop(shown, boxes);
    }

    function abandon(event: PointerEvent) {
        if (event.pointerId === pointerId) stop();
    }

    function cancel() {
        if (phase === 'pressed') return stop();
        phase = 'cancelled';
        onShow(null);
    }

    function escape(event: KeyboardEvent) {
        if (event.key !== 'Escape' || phase !== 'dragging') return;
        event.preventDefault();
        event.stopImmediatePropagation();
        cancel();
    }

    function stop() {
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', release);
        window.removeEventListener('pointercancel', abandon);
        window.removeEventListener('keydown', escape, true);
        area.removeEventListener('scroll', follow);
        window.cancelAnimationFrame(frame);
        onShow(null);
        onStop();
    }

    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', release);
    window.addEventListener('pointercancel', abandon);
    window.addEventListener('keydown', escape, true);
    return { pen: pointerType === 'pen', cancel, stop };
}
