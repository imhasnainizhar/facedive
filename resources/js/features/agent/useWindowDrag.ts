import { useCallback, useEffect, useRef } from 'react';
import type { KeyboardEvent, PointerEvent, RefObject } from 'react';
import { prefersReducedMotion } from '@/lib/motion';
import { boxAt, clampBox, clampDockWidth, resizeBox } from './geometry';
import type { Area, Box, Edge, Place } from './geometry';
import { layoutOf } from './settle';
import type { createSettle } from './settle';
import { releaseSpeed, resist, throwBox } from './spring';
import type { Sample } from './spring';

const KEY_STEP = 24;

export const phone = () => window.matchMedia('(max-width: 767.98px)').matches;

export type Room = Area & { itemPanelWidth: number };

type Gesture = {
    pointer: number;
    edge: Edge | 'move';
    x: number;
    y: number;
    from: Box;
    before: Place;
    next: Place;
    moved: boolean;
    pressedWhileSettling: boolean;
    samples: Sample[];
    stopListening: () => void;
};

function end(current: RefObject<Gesture | null>): Gesture | null {
    const held = current.current;
    current.current = null;
    held?.stopListening();
    return held;
}

type Deps = {
    panel: RefObject<HTMLElement | null>;
    room: Room | null;
    place: Place;
    box: Box | null;
    dockWidth: number;
    settle: ReturnType<typeof createSettle>;
    change: (next: Place) => void;
    commit: (next: Place) => void;
};

const ARROWS: Record<string, readonly [number, number]> = {
    ArrowLeft: [-KEY_STEP, 0],
    ArrowRight: [KEY_STEP, 0],
    ArrowUp: [0, -KEY_STEP],
    ArrowDown: [0, KEY_STEP],
};

/** The move and resize gesture of the agent's window, by pointer and by arrow key (BH-APP-11, 13). */
export function windowDrag(current: RefObject<Gesture | null>, deps: Deps) {
    const { panel: panelRef, room, place, box, dockWidth, settle, change, commit } = deps;
    const { docked } = place;

    function layoutPlace(area: Room): Box {
        const panel = panelRef.current;
        if (docked) return { right: 0, bottom: 0, width: dockWidth, height: area.height };
        if (box !== null || panel === null) return box ?? { right: 0, bottom: 0, width: 0, height: 0 };
        const { left, top, width, height } = layoutOf(panel);
        return boxAt(left, top, width, height, area);
    }

    /** At the size it is settling to, not the size on screen. */
    function visiblePlace(panel: HTMLElement, area: Room): Box {
        const { left, top } = settle.visible(panel);
        const { width, height } = layoutOf(panel);
        return boxAt(left, top, width, height, area);
    }

    function resized(base: Place, edge: Edge, from: Box, dx: number, dy: number, area: Room): Place {
        if (docked) return { ...base, dockWidth: clampDockWidth(from.width - dx, area) };
        return { ...base, box: resizeBox(from, edge, dx, dy, area) };
    }

    /** A move springs back by itself: only the drawing ever left its place. */
    function cancel() {
        const held = end(current);
        if (held === null) return;
        if (held.edge !== 'move') return change(held.before);
        if (prefersReducedMotion()) settle.halt();
        else settle.release();
    }

    /** Ahead of the panel's and the page's own handlers, so the first Escape ends the gesture and nothing else. */
    function listenForEscape(): () => void {
        const onKey = (event: globalThis.KeyboardEvent) => {
            if (event.key !== 'Escape') return;
            event.preventDefault();
            event.stopPropagation();
            cancel();
        };
        window.addEventListener('keydown', onKey, true);
        return () => window.removeEventListener('keydown', onKey, true);
    }

    function grab(edge: Edge | 'move') {
        return (event: PointerEvent<HTMLElement>) => {
            const panel = panelRef.current;
            if (event.button !== 0 || panel === null || room === null || phone()) return;
            if (edge === 'move' && (docked || (event.target as Element).closest('button, a, input') !== null)) return;
            event.preventDefault();
            event.currentTarget.setPointerCapture(event.pointerId);
            const pressedWhileSettling = settle.moving();
            let from: Box;
            let next = place;
            if (edge === 'move') {
                from = visiblePlace(panel, room);
                settle.hold();
            } else {
                // A resize changes the layout itself, so a window still settling is put down where it is seen.
                from = pressedWhileSettling && !docked ? visiblePlace(panel, room) : layoutPlace(room);
                settle.halt();
                if (pressedWhileSettling && !docked) {
                    next = { ...place, box: from };
                    change(next);
                }
            }
            end(current);
            current.current = {
                stopListening: listenForEscape(),
                before: place,
                pointer: event.pointerId,
                edge,
                x: event.clientX,
                y: event.clientY,
                from,
                next,
                moved: false,
                pressedWhileSettling,
                samples: [{ t: event.timeStamp, x: event.clientX, y: event.clientY }],
            };
        };
    }

    function drag(event: PointerEvent) {
        const held = current.current;
        const panel = panelRef.current;
        if (held === null || held.pointer !== event.pointerId || panel === null || room === null) return;
        const dx = event.clientX - held.x;
        const dy = event.clientY - held.y;
        // A click that shakes is not a move.
        if (!held.moved && Math.abs(dx) < 3 && Math.abs(dy) < 3) return;
        held.moved = true;
        if (held.edge !== 'move') {
            held.next = resized(held.next, held.edge, held.from, dx, dy, room);
            return change(held.next);
        }
        held.samples = [...held.samples.slice(-9), { t: event.timeStamp, x: event.clientX, y: event.clientY }];
        const wanted = { ...held.from, right: held.from.right - dx, bottom: held.from.bottom - dy };
        const inside = clampBox(wanted, room);
        const give = prefersReducedMotion() ? () => 0 : resist;
        const layout = layoutOf(panel);
        settle.follow(
            room.width - layout.width - layout.left - inside.right - give(wanted.right - inside.right),
            room.height - layout.height - layout.top - inside.bottom - give(wanted.bottom - inside.bottom),
        );
    }

    function drop(event: PointerEvent) {
        const held = current.current;
        const panel = panelRef.current;
        if (held?.pointer !== event.pointerId || panel === null || room === null) return;
        end(current);
        if (held.edge !== 'move') {
            if (held.moved || held.pressedWhileSettling) commit(held.next);
            return;
        }
        if (!held.moved && !held.pressedWhileSettling) return settle.release();
        const still = prefersReducedMotion() || !held.moved;
        const speed = still ? { x: 0, y: 0 } : releaseSpeed(held.samples, event.timeStamp);
        const landing = throwBox(visiblePlace(panel, room), speed, room);
        settle.springAfterLayout(settle.visible(panel), landing.speed);
        commit({ ...held.next, box: landing.box });
    }

    function pointerCancel(event: PointerEvent) {
        if (current.current?.pointer === event.pointerId) cancel();
    }

    function resizeByKey(edge: Edge) {
        return (event: KeyboardEvent) => {
            const arrow = ARROWS[event.key];
            if (arrow === undefined || room === null) return;
            event.preventDefault();
            settle.halt();
            commit(resized(place, edge, layoutPlace(room), arrow[0], arrow[1], room));
        };
    }

    return {
        handlers: (edge: Edge | 'move') => ({
            onPointerDown: grab(edge),
            onPointerMove: drag,
            onPointerUp: drop,
            onPointerCancel: pointerCancel,
            onLostPointerCapture: drop,
        }),
        resizeByKey,
    };
}

export function useWindowDrag(deps: Deps) {
    const current = useRef<Gesture | null>(null);
    const abandon = useCallback(() => void end(current), []);
    useEffect(() => abandon, [abandon]);

    return { ...windowDrag(current, deps), abandon };
}
