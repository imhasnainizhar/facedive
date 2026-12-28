import { Link } from '@inertiajs/react';
import { useRef } from 'react';
import { buttonClasses } from '@/components/ui/Button';
import { clamp, smoothstep } from '@/lib/math';
import type { Mode } from '@/types';
import { ENDING_HOURS, EndingWindow, RUN_COUNT } from './EndingWindow';
import { land } from './flight';
import { BESIDE, useCinema, useViewport } from './media';
import { fitHourHeight, mix, paint, topAt, useRestWhenStill } from './motion';
import { EndingSky, useScrollProgress } from './scene';
import { SiteFooter } from './SiteFooter';
import { signUpLabel } from './signUp';

/** The share of the held stretch one run takes to land, and the share between one start and the next. */
const FALL = 0.18;
const BETWEEN = (0.98 - FALL) / (RUN_COUNT - 1);

export function Ending({ mode }: { mode: Mode }) {
    const scene = useRef<HTMLDivElement>(null);
    const stage = useRef<HTMLDivElement>(null);
    const headline = useRef<HTMLDivElement>(null);
    const dusk = useRef<HTMLDivElement>(null);
    const progress = useRef(0);
    const cinema = useCinema(BESIDE);
    const { height } = useViewport();
    // The whole screen stays in view while the runs land.
    const hourHeight = fitHourHeight(height, { reserve: 210, hours: ENDING_HOURS, min: 32, max: 52 });
    useRestWhenStill(cinema, scene);

    useScrollProgress(scene, (p) => {
        progress.current = p;
    });
    useScrollProgress(stage, (p) => {
        const root = stage.current;
        const app = root?.firstElementChild;
        if (!cinema || !root || !(app instanceof HTMLElement)) return;
        const top = topAt(p, root);
        const view = window.innerHeight;
        const rise = clamp((view - top) / view, 0, 1);
        const held = clamp((76 - top) / Math.max(1, root.offsetHeight - app.offsetHeight), 0, 1);
        paint(
            headline.current,
            `translateY(${mix(0, -view * 0.1, smoothstep(0, 1, rise))}px)`,
            1 - 0.8 * smoothstep(0.35, 0.8, rise),
        );
        paint(app, `translateY(${mix(view * 0.18, 0, smoothstep(0, 0.9, rise))}px)`);
        paint(dusk.current, '', smoothstep(0.2, 1, rise));
        for (let i = 0; i < RUN_COUNT; i += 1) {
            const fall = clamp((held - 0.02 - i * BETWEEN) / FALL, 0, 1);
            const block = root.querySelector<HTMLElement>(`[data-arrive="${i}"]`);
            if (block) {
                land(block, fall > 0, fall);
                block.style.transform = `translateY(${-28 * (1 - smoothstep(0, 0.5, fall))}px) ${block.style.transform}`;
            }
            paint(root.querySelector<HTMLElement>(`[data-card="${i}"]`), '', smoothstep(0, 0.4, fall));
        }
    });

    return (
        <div ref={scene} className="relative isolate flex flex-col">
            <EndingSky className="-z-20" progress={progress} />
            <div ref={dusk} data-motion aria-hidden="true" className="l-dusk -z-10" />
            <section
                aria-labelledby="ending-title"
                className={`flex flex-col items-center px-4 md:px-8 ${cinema ? 'pt-[30vh]' : 'pt-32'}`}
            >
                <div className={cinema ? 'sticky top-[24vh]' : ''}>
                    <div ref={headline} data-motion className="flex max-w-[1000px] flex-col items-center text-center">
                        <h2 id="ending-title" className="l-display text-balance">
                            Put your whole week on one calendar.
                        </h2>
                        <div className="mt-8 flex flex-wrap justify-center gap-3">
                            <Link
                                href="/register"
                                data-main-button
                                className={buttonClasses({ variant: 'primary', size: 'lg' })}
                            >
                                {signUpLabel(mode)}
                            </Link>
                            <Link href="/login" className={buttonClasses({ variant: 'quiet', size: 'lg' })}>
                                Sign in
                            </Link>
                        </div>
                    </div>
                </div>
                <div
                    ref={stage}
                    className={`relative w-full max-w-[1320px] ${cinema ? 'mt-[30vh] h-[280vh]' : 'mt-16'}`}
                >
                    <div data-motion className={cinema ? 'sticky top-[76px]' : ''}>
                        <EndingWindow hourHeight={hourHeight} />
                    </div>
                </div>
            </section>
            <div className={`l-ground ${cinema ? '' : 'mt-16'}`}>
                <SiteFooter mode={mode} />
            </div>
        </div>
    );
}
