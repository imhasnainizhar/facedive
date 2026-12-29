// The small pieces of the app set inside the headline. They are decoration: the sentence reads whole without them.
import { useEffect, useRef } from 'react';
import { Icon } from '@/components/ui/Icon';
import { useReducedMotion } from '@/lib/motion';

export function TickChip() {
    return (
        <span aria-hidden="true" className="l-chip">
            <span className="grid size-[1.15em] place-items-center rounded-check bg-accent-fill text-accent-on">
                <Icon name="check" size={11} strokeWidth={3} className="l-tick" />
            </span>
            Pay invoices
        </span>
    );
}

export function EventChip() {
    return (
        <span aria-hidden="true" className="l-chip bg-tint-blue!">
            <Icon name="calendar" size={13} />
            Design review 11:00
        </span>
    );
}

export function ClockChip() {
    const hours = useRef<SVGLineElement>(null);
    const minutes = useRef<SVGLineElement>(null);
    const seconds = useRef<SVGLineElement>(null);
    const digits = useRef<HTMLSpanElement>(null);
    const chip = useRef<HTMLSpanElement>(null);
    const reduced = useReducedMotion();

    useEffect(() => {
        const tick = () => {
            const now = new Date();
            const turn = (hand: SVGLineElement | null, degrees: number) =>
                hand?.setAttribute('transform', `rotate(${degrees} 12 12)`);
            turn(hours.current, ((now.getHours() % 12) + now.getMinutes() / 60) * 30);
            turn(minutes.current, now.getMinutes() * 6);
            turn(seconds.current, now.getSeconds() * 6);
            if (digits.current) {
                digits.current.textContent = now.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
            }
        };
        tick();
        if (reduced) return;
        let timer = 0;
        let onScreen = true;
        const run = () => {
            window.clearInterval(timer);
            if (!onScreen || document.hidden) return;
            tick();
            timer = window.setInterval(tick, 1000);
        };
        const watch = new IntersectionObserver(([entry]) => {
            onScreen = entry?.isIntersecting ?? true;
            run();
        });
        if (chip.current) watch.observe(chip.current);
        document.addEventListener('visibilitychange', run);
        return () => {
            window.clearInterval(timer);
            watch.disconnect();
            document.removeEventListener('visibilitychange', run);
        };
    }, [reduced]);

    return (
        <span ref={chip} aria-hidden="true" className="l-chip">
            <svg viewBox="0 0 24 24" className="size-[1.35em]" fill="none" stroke="currentColor" strokeLinecap="round">
                <circle cx="12" cy="12" r="10" strokeWidth="1.7" />
                <line ref={hours} x1="12" y1="12" x2="12" y2="7" strokeWidth="2" />
                <line ref={minutes} x1="12" y1="12" x2="12" y2="5" strokeWidth="1.5" />
                <line ref={seconds} x1="12" y1="12" x2="12" y2="4" strokeWidth="1" />
            </svg>
            <span ref={digits} />
        </span>
    );
}
