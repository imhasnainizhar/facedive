import { useEffect } from 'react';
import { clamp } from '@/lib/math';
import { useReducedMotion } from '@/lib/motion';
import { aim, compress, follow, isSideways, SCROLL_TUNING, wheelGesture, type WheelGesture } from './scrollMath';

/** How far the page may sit from where it was last put before someone else is taken to have moved it. */
const MOVED_PX = 2;
const ARRIVE_PX = 1;

function pixels(event: WheelEvent): number {
    if (event.deltaMode === WheelEvent.DOM_DELTA_LINE) {
        return event.deltaY * SCROLL_TUNING.LINE_PX;
    }

    return event.deltaMode === WheelEvent.DOM_DELTA_PAGE ? event.deltaY * window.innerHeight : event.deltaY;
}

function scrollsInside(target: EventTarget | null, delta: number): boolean {
    let element = target instanceof Element ? target : null;

    for (
        ;
        element && element !== document.body && element !== document.documentElement;
        element = element.parentElement
    ) {
        if (element.scrollHeight <= element.clientHeight) {
            continue;
        }

        const { overflowY, overscrollBehaviorY } = getComputedStyle(element);

        if (overflowY !== 'auto' && overflowY !== 'scroll') {
            continue;
        }

        const room =
            delta < 0 ? element.scrollTop > 0 : element.scrollTop < element.scrollHeight - element.clientHeight - 1;

        if (room || overscrollBehaviorY !== 'auto') {
            return true;
        }
    }

    return false;
}

function pageLocked(): boolean {
    return [document.documentElement, document.body].some((element) =>
        ['hidden', 'clip'].includes(getComputedStyle(element).overflowY),
    );
}

function pageEnd(): number {
    const page = document.scrollingElement ?? document.documentElement;

    return Math.max(0, page.scrollHeight - page.clientHeight);
}

function balance(): () => void {
    let frame = 0;
    let last = 0;
    let position = 0;
    let goal = 0;
    /** The page's own report of where we put it, which may be rounded. */
    let put = 0;
    let gesture: WheelGesture | null = null;

    const stop = () => {
        cancelAnimationFrame(frame);
        frame = 0;
        last = 0;
    };

    const elsewhere = () => Math.abs(window.scrollY - put) > MOVED_PX;

    const tick = (now: number) => {
        // The scrollbar, a key, a link or a script moved the page: it is theirs now.
        if (elsewhere()) {
            stop();
            return;
        }

        const seconds = last ? Math.min(0.1, (now - last) / 1000) : 1 / 60;
        last = now;
        // The page may have grown or shrunk since the wheel turned.
        goal = Math.min(goal, pageEnd());
        position = follow(position, goal, seconds, {
            ease: SCROLL_TUNING.GLIDE_SECONDS,
            topSpeed: SCROLL_TUNING.TOP_SPEED * window.innerHeight,
            arrive: ARRIVE_PX,
        });

        // Instant: a page styled to scroll smoothly would otherwise ease every one of these steps again.
        window.scrollTo({ top: position, behavior: 'instant' });
        put = window.scrollY;

        if (position === goal) {
            stop();
        } else {
            frame = requestAnimationFrame(tick);
        }
    };

    const onWheel = (event: WheelEvent) => {
        gesture = wheelGesture(gesture, event);

        // Zoom (ctrl, and a trackpad pinch), sideways scrolling and wheels already spoken for.
        if (
            event.defaultPrevented ||
            !event.cancelable ||
            event.ctrlKey ||
            event.metaKey ||
            event.shiftKey ||
            isSideways(gesture) ||
            scrollsInside(event.target, event.deltaY) ||
            pageLocked()
        ) {
            stop();
            return;
        }

        const gliding = frame !== 0 && !elsewhere();
        const from = gliding ? position : window.scrollY;
        const lead = SCROLL_TUNING.MAX_LEAD * window.innerHeight;
        const next = clamp(aim(from, gliding ? goal : from, compress(pixels(event)), lead), 0, pageEnd());

        // At either end with nothing to do, the wheel stays the browser's.
        if (!gliding && Math.abs(next - from) < ARRIVE_PX) {
            return;
        }

        event.preventDefault();
        goal = next;

        if (!gliding) {
            stop();
            position = from;
            put = window.scrollY;
            frame = requestAnimationFrame(tick);
        }
    };

    const listening = new AbortController();
    const { signal } = listening;

    window.addEventListener('wheel', onWheel, { passive: false, signal });

    // Anything else that means "take me there" ends the glide before it can fight.
    for (const type of ['keydown', 'pointerdown', 'touchstart', 'hashchange']) {
        window.addEventListener(type, stop, { passive: true, capture: true, signal });
    }

    return () => {
        listening.abort();
        stop();
    };
}

export function useBalancedScroll(): void {
    const reduced = useReducedMotion();

    useEffect(() => (reduced ? undefined : balance()), [reduced]);
}
