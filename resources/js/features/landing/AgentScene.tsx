import { useRef } from 'react';
import { Icon } from '@/components/ui/Icon';
import { Spinner } from '@/components/ui/Spinner';
import { BRAND_NAME } from '@/brand';
import { clamp, smoothstep } from '@/lib/math';
import { CHANGES, PLAN_DAYS, REQUEST } from './agentPlan';
import { fly, land } from './flight';
import { BESIDE, useCinema, useNarrow, useViewport } from './media';
import { fitHourHeight, mix, paint, pinnedAt, useRestWhenStill } from './motion';
import { PlanFlyer } from './PlanFlyer';
import { iconOf, PLAN_ITEMS, range, TODAY_INDEX } from './sample';
import { useScrollProgress } from './scene';
import { typeRequest, Typed } from './Typed';
import { Bubble, ChangeLine, DockPicture } from './week/DockPicture';
import { AppWindow } from './week/AppWindow';
import type { WeekItem } from './week/Week';
import { keyed } from './week/sampleWeek';

const ITEMS: readonly WeekItem[] = [
    ...keyed(PLAN_ITEMS),
    ...CHANGES.map((change, arrive) => ({ ...change.item, key: `change-${arrive}`, arrive })),
];

/** Where the first change starts in the pinned stretch, and how much of it each one takes. */
const FIRST = 0.16;
const EACH = 0.25;

export function AgentScene({ platform }: { platform: boolean }) {
    const section = useRef<HTMLElement>(null);
    const stage = useRef<HTMLDivElement>(null);
    const cinema = useCinema(BESIDE);
    const narrow = useNarrow();
    const { height } = useViewport();
    // The whole window fits under the heading while pinned.
    const hourHeight = cinema ? fitHourHeight(height, { reserve: 366, hours: 9, min: 34, max: 56 }) : 44;
    useRestWhenStill(cinema, section);

    useScrollProgress(section, (p) => {
        const root = section.current;
        const origin = stage.current?.getBoundingClientRect();
        if (!cinema || !root || !origin) return;
        const t = pinnedAt(p, root);
        const get = (selector: string) => root.querySelector<HTMLElement>(selector);
        // Every rect is read before the first style is written, so a frame lays the page out once.
        const changes = CHANGES.map((_, i) => {
            const card = get(`[data-change="${i}"]`);
            const block = get(`[data-arrive="${i}"]`);
            return {
                card,
                block,
                flyer: get(`[data-flyer="${i}"]`),
                from: card?.getBoundingClientRect(),
                to: block?.getBoundingClientRect(),
            };
        });

        typeRequest(root, clamp((t - 0.01) / 0.12, 0, 1), t >= 0.14);
        paint(get('[data-working]'), '', smoothstep(0.14, 0.16, t) * (1 - smoothstep(0.89, 0.91, t)));
        paint(get('[data-answer]'), '', smoothstep(0.91, 0.94, t));

        changes.forEach(({ card, block, flyer, from, to }, i) => {
            // Past 1 the block is still settling while the next card appears.
            const u = (t - FIRST - i * EACH) / EACH;
            const appear = smoothstep(0, 0.14, u);
            const travel = smoothstep(0.3, 0.86, u);
            paint(card, `translateY(${mix(10, 0, appear)}px)`, appear);
            if (!flyer || !block || !from || !to) return;
            land(block, travel >= 1, clamp((u - 0.86) / 0.24, 0, 1));
            fly(flyer, from, to, origin, smoothstep(0.18, 0.3, u), travel);
        });
    });

    return (
        <section
            ref={section}
            aria-labelledby="agent-title"
            className={cinema ? 'relative mt-32 h-[460vh]' : 'relative mt-32'}
        >
            <div
                className={
                    cinema
                        ? 'sticky top-0 flex h-screen flex-col justify-center overflow-hidden px-8 pt-16'
                        : 'px-4 md:px-8'
                }
            >
                <div className="mx-auto w-full max-w-[1200px]">
                    <h2 id="agent-title" className="l-h3 text-balance text-center">
                        Ask for a plan, watch it land
                    </h2>
                    <p className="mx-auto mt-2 max-w-[760px] text-balance text-center text-body text-secondary">
                        The agent adds, moves and edits, and you can undo each change. It asks before it deletes
                        anything.
                        {platform ? ` On ${BRAND_NAME} it comes with Pro.` : ' It runs on your own AI key.'}
                    </p>
                    <div ref={stage} className="relative mt-6">
                        <AppWindow
                            label={`${BRAND_NAME} with the agent beside three days of a sample week.`}
                            week={{ items: ITEMS, days: narrow ? [TODAY_INDEX] : PLAN_DAYS, hourHeight }}
                            dock={
                                <DockPicture composer={<Typed text={REQUEST} />}>
                                    <Bubble>{REQUEST}</Bubble>
                                    <ul className="flex flex-col gap-2">
                                        {CHANGES.map((change, i) => (
                                            <li key={change.item.title} data-change={i} data-motion>
                                                <ChangeLine
                                                    icon={iconOf(change.item)}
                                                    title={change.item.title}
                                                    detail={`Added · ${change.day} ${range(change.item)}`}
                                                />
                                            </li>
                                        ))}
                                    </ul>
                                    <div className="grid *:[grid-area:1/1]">
                                        {cinema ? (
                                            <p
                                                data-working
                                                className="flex items-center gap-2 self-start text-secondary opacity-0"
                                            >
                                                <Spinner />
                                                Looking at your week
                                            </p>
                                        ) : null}
                                        <div data-answer data-motion>
                                            <p>I added three blocks to your free time.</p>
                                            <p className="mt-2 flex items-center gap-1.5 font-medium">
                                                <Icon name="undo" size={14} />
                                                Undo all
                                            </p>
                                        </div>
                                    </div>
                                </DockPicture>
                            }
                        />
                        {cinema
                            ? CHANGES.map((change, i) => (
                                  <PlanFlyer key={change.item.title} index={i} day={change.day} item={change.item} />
                              ))
                            : null}
                    </div>
                </div>
            </div>
        </section>
    );
}
