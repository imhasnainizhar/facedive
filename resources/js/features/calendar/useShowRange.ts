import { useLayoutEffect } from 'react';
import type { RefObject } from 'react';
import type { Range } from './select';
import { prefersReducedMotion } from '@/lib/motion';

export function useShowRange(
    scroller: RefObject<HTMLDivElement | null>,
    hours: RefObject<HTMLDivElement | null>,
    range: Range | null,
    firstDay: string | undefined,
    openingScroll: (box: HTMLDivElement) => void,
) {
    const open = range !== null;

    // Declared first, so it runs first: after the scroll to the range it would undo it.
    useLayoutEffect(() => {
        if (scroller.current !== null) openingScroll(scroller.current);
    }, []);

    // End room as wide as what the panel covers, so that even the last day can be scrolled clear of it.
    useLayoutEffect(() => {
        const box = scroller.current;
        const content = box?.firstElementChild;
        const panel = document.querySelector<HTMLElement>('[data-side-panel]');
        if (!open || box === null || !(content instanceof HTMLElement) || panel === null) return;
        const covered = box.getBoundingClientRect().right - panelLeft(panel);
        content.style.paddingRight = `${Math.max(0, covered)}px`;
        return () => {
            content.style.paddingRight = '';
        };
    }, [open]);

    useLayoutEffect(() => {
        const box = scroller.current;
        const panel = document.querySelector<HTMLElement>('[data-side-panel]');
        if (range === null || box === null || panel === null) return;
        const day = box.querySelector(`[data-slot="${CSS.escape(range.date)}"]`)?.getBoundingClientRect();
        if (day === undefined) return;
        const from = box.getBoundingClientRect().left + (hours.current?.offsetLeft ?? 0);
        const to = Math.min(box.getBoundingClientRect().right, panelLeft(panel));
        // Just far enough, and never so far that the day's start goes under the hours.
        const by = day.left < from ? day.left - from : Math.max(0, Math.min(day.right - to, day.left - from));
        if (by === 0) return;
        box.scrollBy({ left: by, behavior: prefersReducedMotion() ? 'auto' : 'smooth' });
    }, [range?.date, range?.startMinute, range?.durationMinutes, firstDay]);
}

/** By its width, so that a panel still sliding in counts where it will stand. */
const panelLeft = (panel: HTMLElement) => document.documentElement.clientWidth - panel.offsetWidth;
