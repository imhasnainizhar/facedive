import { Link } from '@inertiajs/react';
import { smoothstep } from '@/lib/math';
import { useRef } from 'react';
import type { PointerEvent } from 'react';
import { buttonClasses } from '@/components/ui/Button';
import type { Mode } from '@/types';
import { BRAND_NAME } from '@/brand';
import { ClockChip, EventChip, TickChip } from './HeroChips';
import { useCinema, useNarrow } from './media';
import { mix, paint, topAt, useRestWhenStill } from './motion';
import { HeroScene, useScrollProgress } from './scene';
import { signUpLabel } from './signUp';
import { Week } from './week/Week';
import { HERO_ITEMS } from './sample';
import { daysShown, keyed } from './week/sampleWeek';

const ITEMS = keyed(HERO_ITEMS);

/** The calendar lies back while its top is this far down the window, as shares of the window's height, and stands */
/** flat once it has risen to the second. */
const LEANING_AT = 0.62;
const FLAT_AT = 0.15;

export function Hero({ mode }: { mode: Mode }) {
    const section = useRef<HTMLElement>(null);
    const stage = useRef<HTMLDivElement>(null);
    const turn = useRef<HTMLDivElement>(null);
    const tilt = useRef<HTMLDivElement>(null);
    const progress = useRef(0);
    const cinema = useCinema();
    const narrow = useNarrow();
    useRestWhenStill(cinema, section);

    useScrollProgress(section, (p) => {
        progress.current = p;
    });
    useScrollProgress(stage, (p) => {
        if (!cinema || !stage.current) return;
        const lean = smoothstep(FLAT_AT, LEANING_AT, topAt(p, stage.current) / window.innerHeight);
        paint(
            turn.current,
            `rotateX(${mix(0, 18, lean)}deg) rotateZ(${mix(0, -2, lean)}deg) scale(${mix(1, 0.96, lean)})`,
        );
    });

    function follow(event: PointerEvent<HTMLElement>) {
        if (!cinema || event.pointerType !== 'mouse') return;
        const x = event.clientX / window.innerWidth - 0.5;
        const y = event.clientY / window.innerHeight - 0.5;
        paint(tilt.current, `rotateX(${-y * 4}deg) rotateY(${x * 6}deg)`);
    }

    return (
        <section
            ref={section}
            onPointerMove={follow}
            onPointerLeave={() => paint(tilt.current, '')}
            className="relative isolate flex flex-col items-center px-4 pt-32 md:px-8"
        >
            <HeroScene
                className="-z-10 [mask-image:linear-gradient(to_bottom,black_75%,transparent)]"
                progress={progress}
            />
            <div className="flex max-w-[1100px] flex-col items-center text-center">
                <h1 className="l-display l-hero text-balance">
                    Your week, <TickChip /> planned <EventChip /> <br className="max-lg:hidden" />
                    by an agent <ClockChip /> you choose.
                </h1>
                <p className="mt-5 max-w-[680px] text-balance text-[18px] leading-7 text-secondary md:text-[20px]">
                    {BRAND_NAME} puts your tasks and events on one calendar and lets an agent plan around them.
                </p>
                <div className="mt-6 flex flex-wrap justify-center gap-3">
                    <Link
                        href="/register"
                        data-main-button
                        className={buttonClasses({ variant: 'primary', size: 'lg' })}
                    >
                        {signUpLabel(mode)}
                    </Link>
                    {mode === 'platform' ? (
                        <a href="#self-host" className={buttonClasses({ variant: 'quiet', size: 'lg' })}>
                            Self-host it
                        </a>
                    ) : (
                        <Link href="/login" className={buttonClasses({ variant: 'quiet', size: 'lg' })}>
                            Sign in
                        </Link>
                    )}
                </div>
            </div>
            <div ref={stage} className="l-perspective mt-12 w-full max-w-[1120px]">
                <div ref={turn} data-motion className="l-3d origin-top">
                    <div ref={tilt} data-motion className="l-3d l-follow">
                        <div
                            role="img"
                            aria-label={`${BRAND_NAME} calendar showing a sample week of tasks, events and agent runs.`}
                        >
                            <div aria-hidden="true">
                                <Week items={ITEMS} days={daysShown(narrow)} className="l-window" />
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </section>
    );
}
