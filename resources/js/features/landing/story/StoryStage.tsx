import { useRef } from 'react';
import { clamp } from '@/lib/math';
import { useViewport } from '../media';
import { mix, paint, pinnedAt } from '../motion';
import { useScrollProgress } from '../scene';
import { Week } from '../week/Week';
import { STORY_ITEMS } from '../sample';
import { ALL_DAYS, keyed } from '../week/sampleWeek';
import { STEPS } from './steps';
import { stepAt } from './timeline';

const PLANES = ['grid', 'tasks', 'events', 'runs'] as const;
const PERSPECTIVE = 2200;
const ITEMS = keyed(STORY_ITEMS);
/** Depths in pixels. The grid stays behind; the other planes rest just in front of it and come forward in turn. */
const GRID_AWAY = -180;
const GRID_REST = -60;
const PLANE_REST = -30;
const PLANE_AWAY = -90;
const PLANE_FRONT = 50;

/** The week at a size whose titles read: drawn narrow enough to fit, then enlarged where the screen has room. */
function fit(width: number, height: number) {
    const words = Math.min(360, Math.max(230, width * 0.23));
    const room = width - words - 24;
    const tall = height - 150;
    const zoom = Math.min(1.35, Math.max(1, Math.min(room / 880, tall / 608)));

    return {
        words,
        zoom,
        width: Math.min(940, room / zoom),
        hourHeight: Math.round(Math.min(64, Math.max(40, (tall / zoom - 106) / 9))),
    };
}

export function StoryStage() {
    const section = useRef<HTMLElement>(null);
    const board = useRef<HTMLDivElement>(null);
    const { width, height } = useViewport();
    const size = fit(width, height);

    useScrollProgress(section, (p) => {
        const root = section.current;
        if (!root) return;
        const at = stepAt(pinnedAt(p, root));
        const flat = clamp(at - (STEPS.length - 2), 0, 1);
        const tilt = 1 - flat;

        paint(
            board.current,
            flat > 0.999 ? '' : `rotateX(${-7 * tilt}deg) rotateY(${-3 * tilt}deg) scale(${mix(0.95, 1, flat)})`,
        );
        PLANES.forEach((plane, i) => {
            const active = clamp(1 - Math.abs(at - i), 0, 1);
            const grid = plane === 'grid';
            // The first step is the empty week, so nothing shows through it.
            const idle = grid ? 0.45 : mix(0, 0.07, clamp(at, 0, 1));
            const apart = grid
                ? mix(GRID_AWAY, GRID_REST, clamp(1 - at, 0, 1))
                : mix(mix(PLANE_REST, PLANE_AWAY, clamp(at, 0, 1)), PLANE_FRONT, active) + i * 2;
            const depth = mix(apart, i, flat);
            // Shrunk by what the distance would enlarge, so a block stays over its own day.
            paint(
                root.querySelector<HTMLElement>(`[data-layer="${plane}"]`),
                flat > 0.999 ? '' : `translateZ(${depth}px) scale(${(PERSPECTIVE - depth) / PERSPECTIVE})`,
                mix(mix(idle, 1, active), 1, flat),
            );
        });
        const current = Math.round(at);
        root.querySelectorAll<HTMLElement>('[data-caption]').forEach((caption, i) => {
            caption.toggleAttribute('data-current', i === current);
            caption.toggleAttribute('data-passed', i < current);
        });
    });

    return (
        <section ref={section} aria-labelledby="story-title" className="relative mt-32 h-[450vh]">
            <h2 id="story-title" className="sr-only">
                A sample week, layer by layer
            </h2>
            <div className="sticky top-0 h-screen overflow-hidden">
                <div aria-hidden="true" className="l-soft-edge absolute inset-0">
                    <div
                        className="absolute top-1/2 flex -translate-y-1/2 justify-center pt-12"
                        style={{ left: size.words, right: 24 }}
                    >
                        <div style={{ zoom: size.zoom, width: size.width, perspective: PERSPECTIVE }}>
                            <div ref={board} className="l-3d">
                                <Week items={ITEMS} days={ALL_DAYS} hourHeight={size.hourHeight} />
                            </div>
                        </div>
                    </div>
                </div>
                <div aria-hidden="true" className="l-falloff" style={{ width: size.words + 40 }} />
                <ol className="absolute left-8 top-1/2" style={{ width: size.words - 56 }}>
                    {STEPS.map((step, i) => (
                        <li
                            key={step.layer}
                            data-caption={i}
                            data-current={i === 0 ? '' : undefined}
                            className="l-caption absolute inset-x-0 top-0"
                        >
                            <div className="-translate-y-1/2">
                                <h3 className="l-h3 text-balance">{step.title}</h3>
                                <p className="mt-3 text-body text-secondary">{step.line}</p>
                            </div>
                        </li>
                    ))}
                </ol>
            </div>
        </section>
    );
}
