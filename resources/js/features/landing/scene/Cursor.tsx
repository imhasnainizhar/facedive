import { useEffect, useRef, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { useReducedMotion } from '@/lib/motion';
import { follow } from './scrollMath';

const RING = 56;
const DOT = 6;
const REST = 0.6;
const OVER = 1;
const PRESS = 0.78;
/** Seconds in which the ring covers about 63% of what it is behind the mouse. */
const LAG_SECONDS = 0.1;

const TARGETS = 'a, button, [data-cursor]';
const TEXT_FIELDS =
    'textarea, [contenteditable]:not([contenteditable="false"]), input:not([type="button"], [type="submit"], [type="reset"], [type="checkbox"], [type="radio"], [type="range"], [type="color"], [type="file"], [type="image"])';

const HIDE_NATIVE = 'html.fd-cursor, html.fd-cursor * { cursor: none !important; }';

export function Cursor() {
    const reduced = useReducedMotion();
    // The portal needs a document, which a server render does not have.
    const inBrowser = useSyncExternalStore(
        () => () => {},
        () => true,
        () => false,
    );

    return inBrowser && !reduced ? <AnimatedCursor /> : null;
}

function AnimatedCursor() {
    const dot = useRef<HTMLDivElement>(null);
    const ring = useRef<HTMLDivElement>(null);
    const tag = useRef<HTMLDivElement>(null);

    useEffect(() => {
        const dotEl = dot.current;
        const ringEl = ring.current;
        const tagEl = tag.current;

        if (!dotEl || !ringEl || !tagEl) {
            return;
        }

        const root = document.documentElement;
        const mouse = { x: 0, y: 0 };
        const at = { x: 0, y: 0, scale: REST };
        let shown = false;
        let over = false;
        let pressed = false;
        let frame = 0;
        let last = 0;

        const paint = () => {
            dotEl.style.transform = `translate3d(${mouse.x - DOT / 2}px, ${mouse.y - DOT / 2}px, 0)`;
            ringEl.style.transform = `translate3d(${at.x - RING / 2}px, ${at.y - RING / 2}px, 0) scale(${at.scale})`;
            tagEl.style.transform = `translate3d(${at.x + 20}px, ${at.y + 22}px, 0)`;
        };

        const tick = (now: number) => {
            const seconds = last ? Math.min(1 / 30, (now - last) / 1000) : 1 / 60;
            const goal = (over ? OVER : REST) * (pressed ? PRESS : 1);
            const position = { ease: LAG_SECONDS, arrive: 0.1 };

            at.x = follow(at.x, mouse.x, seconds, position);
            at.y = follow(at.y, mouse.y, seconds, position);
            at.scale = follow(at.scale, goal, seconds, { ease: LAG_SECONDS, arrive: 0.002 });

            const settled = at.x === mouse.x && at.y === mouse.y && at.scale === goal;

            paint();
            last = settled ? 0 : now;
            frame = settled ? 0 : requestAnimationFrame(tick);
        };

        const wake = () => {
            frame ||= requestAnimationFrame(tick);
        };

        const hide = () => {
            shown = false;
            pressed = false;
            root.classList.remove('fd-cursor');
            dotEl.style.opacity = ringEl.style.opacity = tagEl.style.opacity = '0';
        };

        const track = (event: PointerEvent) => {
            const element = event.target instanceof Element ? event.target : null;

            if (event.pointerType !== 'mouse' || element?.closest(TEXT_FIELDS)) {
                hide();
                return;
            }

            mouse.x = event.clientX;
            mouse.y = event.clientY;

            if (!shown) {
                // Appear where the mouse is, not fly in from where it left.
                Object.assign(at, { x: mouse.x, y: mouse.y });
                shown = true;
                root.classList.add('fd-cursor');
                dotEl.style.opacity = ringEl.style.opacity = '1';
            }

            const target = element?.closest(TARGETS);
            const label = target?.getAttribute('data-cursor') ?? '';
            over = Boolean(target);

            if (label) {
                tagEl.textContent = label;
            }

            tagEl.style.opacity = label ? '1' : '0';
            paint();
            wake();
        };

        const press = (event: PointerEvent) => {
            track(event);
            pressed = shown;
            wake();
        };

        const release = () => {
            pressed = false;
            wake();
        };

        const listening = new AbortController();
        const options = { signal: listening.signal, passive: true, capture: true };

        window.addEventListener('pointermove', track, options);
        window.addEventListener('pointerover', track, options);
        window.addEventListener('pointerdown', press, options);
        window.addEventListener('pointerup', release, options);
        window.addEventListener('pointercancel', release, options);
        window.addEventListener('keydown', hide, options);
        window.addEventListener('blur', hide, { signal: listening.signal });
        root.addEventListener('pointerleave', hide, { signal: listening.signal });

        return () => {
            listening.abort();
            cancelAnimationFrame(frame);
            hide();
        };
    }, []);

    return createPortal(
        <div aria-hidden="true">
            <style>{HIDE_NATIVE}</style>
            <div
                ref={ring}
                className="pointer-events-none fixed top-0 left-0 z-[2147483647] rounded-full border-[1.5px] border-white/60 opacity-0 mix-blend-difference transition-opacity duration-150"
                style={{ width: RING, height: RING }}
            />
            <div
                ref={dot}
                className="pointer-events-none fixed top-0 left-0 z-[2147483647] rounded-full bg-[#F2F2F2] opacity-0 mix-blend-difference"
                style={{ width: DOT, height: DOT }}
            />
            <div
                ref={tag}
                className="pointer-events-none fixed top-0 left-0 z-[2147483647] rounded-md bg-[#E8E8E8] px-2 py-0.5 text-xs font-medium whitespace-nowrap text-[#0F0F0F] opacity-0 transition-opacity duration-150"
            />
        </div>,
        document.body,
    );
}
