// Mouse and pen only, so a finger still scrolls (BH-CAL-15). Nothing is a drag until the pointer has moved, so a press
// still opens the item.

import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { PointerEvent as ReactPointerEvent } from 'react';
import { useToast } from '@/components/ui';
import { rebased, subjectOf } from './drag';
import type { Drop, Grab, Subject } from './drag';
import { grabbed, startDrag } from './gesture';
import type { Dragging, Gesture, Options } from './gesture';

type DragOptions = Options & {
    onDrop: (drop: Drop, mode: Grab['mode'], boxes: readonly DOMRect[]) => void;
};

export function useDrag(options: DragOptions) {
    const latest = useRef(options);
    latest.current = options;
    const toast = useToast();
    const [dragging, setDragging] = useState<Dragging | null>(null);
    const gesture = useRef<Gesture | null>(null);
    /** The height of the day heads as last laid out, while a drag is on. */
    const headsHeight = useRef<number | null>(null);

    useEffect(() => {
        const box = latest.current.scroller.current;
        // A pen would otherwise scroll the grid and lose the drag.
        const hold = (event: TouchEvent) => {
            if (gesture.current?.pen === true) event.preventDefault();
        };
        box?.addEventListener('touchmove', hold, { passive: false });
        return () => {
            box?.removeEventListener('touchmove', hold);
            gesture.current?.stop();
        };
    }, []);

    // Another week puts other days under the pointer.
    const firstDay = options.columns[0]?.date;
    useEffect(() => () => gesture.current?.cancel(), [firstDay]);

    // The day heads grow to hold a ghost. The grid scrolls by as much, so the hours stay under the pointer.
    useLayoutEffect(() => {
        const box = latest.current.scroller.current;
        const height = latest.current.header.current?.offsetHeight;
        if (box === null || height === undefined || headsHeight.current === null) return;
        box.scrollTop += height - headsHeight.current;
        headsHeight.current = height;
        if (dragging === null) {
            headsHeight.current = null;
            box.style.overflowAnchor = '';
        }
    }, [dragging]);

    /** The browser's own anchoring would move the hours a second time. */
    function show(next: Dragging | null) {
        const { scroller, header } = latest.current;
        if (next !== null && headsHeight.current === null && scroller.current !== null) {
            scroller.current.style.overflowAnchor = 'none';
            headsHeight.current = header.current?.offsetHeight ?? null;
        }
        setDragging(next);
    }

    function land(grab: Grab, shown: Subject, boxes: DOMRect[]) {
        const { find, scroller, onDrop } = latest.current;
        const { kind, item } = grab.subject;
        const drop = rebased(grab.subject, shown, subjectOf({ kind, id: item.id }, find));
        if (drop === null) return;
        if (drop === 'retimed') {
            toast.show({ message: `\u201c${item.title}\u201d was changed meanwhile, so the newer version stays.` });
            return;
        }
        const key = `[data-grab^="${kind}-${drop.now.id}"]`;
        // An event over midnight is drawn in two parts, and either may be the one held.
        const held = document.activeElement?.closest(key) != null;
        onDrop(drop, grab.mode, boxes);
        if (!held) return;
        // On another day the item is a new element, and the focus went with the old one.
        window.requestAnimationFrame(() => {
            if (document.activeElement !== document.body) return;
            scroller.current?.querySelector<HTMLElement>(`${key} > button`)?.focus({ preventScroll: true });
        });
    }

    function onPointerDown(press: ReactPointerEvent) {
        const { pointerType, button, isPrimary, clientX, clientY, target } = press;
        const area = latest.current.scroller.current;
        if (!isPrimary || button !== 0 || (pointerType !== 'mouse' && pointerType !== 'pen')) return;
        if (area === null || !(target instanceof Element)) return;
        gesture.current?.stop();
        const grab = grabbed(latest.current, target, clientX, clientY);
        if (grab === null) return;
        gesture.current = startDrag({
            grab,
            press,
            area,
            options: () => latest.current,
            onShow: show,
            onDrop: (shown, boxes) => land(grab, shown, boxes),
            onStop: () => (gesture.current = null),
        });
    }

    return { dragging, onPointerDown };
}
