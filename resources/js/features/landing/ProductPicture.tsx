import { useLayoutEffect, useRef, useState } from 'react';
import { Icon } from '@/components/ui/Icon';
import { clock } from '@/features/calendar/dates';
import { PhoneBlock, PhoneStrip } from './PhoneDay';
import { range, SAMPLE_ITEMS, tintOf, TODAY_INDEX, WEEK, WEEK_RANGE } from './sample';
import type { SampleItem } from './sample';
import { BRAND_NAME } from '@/brand';

const FIRST_MINUTE = 9 * 60;
const HOUR_HEIGHT = 48;
const HOURS = 9;
const BODY_HEIGHT = HOURS * HOUR_HEIGHT;
const ALL_DAY_HEIGHT = 28;
const TOP_BAR = 44;
const TITLE_BLOCK = 24 + 48 + 16 + 32;
const WEEKDAY_ROW = 16 + 56;
/** The phone's week line and its day strip, in place of the weekday row. */
const PHONE_ROWS = 12 + 32 + 8 + 56;

type Tier = {
    name: 'full' | 'mid' | 'small';
    /** The width the picture is drawn at before it is scaled; 0 means as wide as the space it has, drawn at full size. */
    width: number;
    sidebar: boolean;
    days: readonly number[];
    pad: number;
    gut: number;
};

// What fits: the whole app on wide screens, the week without the sidebar on tablets, and on phones what the phone
// shows: the day strip and one day.
const TIERS: Record<Tier['name'], Tier> = {
    full: { name: 'full', width: 1200, sidebar: true, days: [0, 1, 2, 3, 4, 5, 6], pad: 32, gut: 48 },
    mid: { name: 'mid', width: 840, sidebar: false, days: [0, 1, 2, 3, 4, 5, 6], pad: 32, gut: 48 },
    small: { name: 'small', width: 0, sidebar: false, days: [TODAY_INDEX], pad: 12, gut: 44 },
};

function tierFor(width: number): Tier {
    if (width >= 900) return TIERS.full;
    if (width >= 560) return TIERS.mid;
    return TIERS.small;
}

const y = (minute: number) => ((minute - FIRST_MINUTE) * HOUR_HEIGHT) / 60;

/**
 * The real app in miniature: sidebar, top bar, Calendar and List tabs, a New button and a 24-hour week grid with
 * tasks and events. It shows only what the app has (BH-APP-07), scales to fit and is a picture, not controls.
 */
export function ProductPicture() {
    const host = useRef<HTMLDivElement>(null);
    const [available, setAvailable] = useState(1200);

    useLayoutEffect(() => {
        const element = host.current;
        if (element === null) return;
        const measure = () => setAvailable(element.clientWidth);
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(element);
        return () => observer.disconnect();
    }, []);

    const tier = tierFor(available);
    const width = tier.width === 0 ? available : tier.width;
    const phone = tier.name === 'small';
    const appHeight = TOP_BAR + TITLE_BLOCK + (phone ? PHONE_ROWS : WEEKDAY_ROW + ALL_DAY_HEIGHT + 1) + BODY_HEIGHT + 1;
    const scale = Math.min(1, available / width);
    const main = width - (tier.sidebar ? 240 : 0);
    const dayWidth = (main - tier.pad * 2 - tier.gut) / tier.days.length;
    const label = `${BRAND_NAME} calendar showing the week of 28 December: tasks and events on one grid.`;

    return (
        <div ref={host} className="w-full">
            <div
                role="img"
                aria-label={label}
                className="relative mx-auto overflow-hidden rounded-panel border border-hairline bg-page shadow-float"
                style={{ width: width * scale, height: appHeight * scale }}
            >
                <div
                    aria-hidden="true"
                    className="absolute left-0 top-0 flex origin-top-left bg-page text-left text-ui tabular-nums text-text"
                    style={{ width, height: appHeight, transform: `scale(${scale})` }}
                >
                    {tier.sidebar ? <PictureSidebar /> : null}
                    <div className="relative flex min-w-0 flex-1 flex-col">
                        <div className="flex h-11 flex-none items-center gap-3" style={{ padding: `0 ${tier.pad}px` }}>
                            <span className="flex items-center gap-2 font-medium">
                                <Icon name="calendar" size={16} className="text-faint" />
                                Calendar
                            </span>
                        </div>
                        <div style={{ padding: `24px ${tier.pad}px 0` }}>
                            <div className="text-title -tracking-[0.02em]">My week</div>
                            <div className="mt-4 flex h-8 items-center gap-1">
                                <span className="flex gap-0.5">
                                    <span className="flex h-7 items-center rounded-row bg-selected px-2.5 font-medium">
                                        Calendar
                                    </span>
                                    <span className="flex h-7 items-center rounded-row px-2.5 font-medium text-secondary">
                                        List
                                    </span>
                                </span>
                                <span className="flex-1" />
                                {phone ? null : (
                                    <>
                                        <span className="mr-1 flex h-7 items-center rounded-row border border-hairline px-2.5 font-medium">
                                            Today
                                        </span>
                                        <span className="grid h-7 w-7 place-items-center text-secondary">
                                            <Icon name="chevron-left" size={16} />
                                        </span>
                                        <span className="grid h-7 w-7 place-items-center text-secondary">
                                            <Icon name="chevron-right" size={16} />
                                        </span>
                                        <span className="mx-2 whitespace-nowrap font-medium">{WEEK_RANGE}</span>
                                    </>
                                )}
                                <span className="flex h-7 items-center gap-1 rounded-row bg-accent-fill px-2.5 font-medium text-white">
                                    <Icon name="plus" size={14} />
                                    New
                                </span>
                            </div>
                        </div>
                        {phone ? (
                            <>
                                <div
                                    className="mt-3 flex h-8 items-center gap-1"
                                    style={{ padding: `0 ${tier.pad}px` }}
                                >
                                    <span className="flex-1 whitespace-nowrap text-secondary">{WEEK_RANGE}</span>
                                    <span className="flex h-7 items-center px-2.5 font-medium">Today</span>
                                    <span className="grid h-7 w-7 place-items-center text-secondary">
                                        <Icon name="chevron-left" size={16} />
                                    </span>
                                    <span className="grid h-7 w-7 place-items-center text-secondary">
                                        <Icon name="chevron-right" size={16} />
                                    </span>
                                </div>
                                <div className="mt-2" style={{ padding: `0 ${tier.pad}px` }}>
                                    <PhoneStrip chosen={TODAY_INDEX} />
                                </div>
                            </>
                        ) : (
                            <div className="mt-4 flex h-14" style={{ padding: `0 ${tier.pad}px` }}>
                                <div style={{ width: tier.gut }} className="flex-none" />
                                {tier.days.map((day) => (
                                    <div
                                        key={day}
                                        className="flex flex-col items-center justify-center gap-0.5"
                                        style={{ width: dayWidth }}
                                    >
                                        <span className="text-small font-medium text-secondary">{WEEK[day]?.name}</span>
                                        <span
                                            className={`grid h-[26px] w-[26px] place-items-center rounded-full font-medium ${day === TODAY_INDEX ? 'bg-accent-fill font-semibold text-white' : ''}`}
                                        >
                                            {WEEK[day]?.num}
                                        </span>
                                    </div>
                                ))}
                            </div>
                        )}
                        {phone ? null : (
                            <div
                                className="flex border-t border-hairline"
                                style={{ height: ALL_DAY_HEIGHT + 1, padding: `0 ${tier.pad}px` }}
                            >
                                <div
                                    style={{ width: tier.gut }}
                                    className="flex-none pr-1.5 pt-1.5 text-right text-small text-secondary"
                                >
                                    All day
                                </div>
                                {tier.days.map((day) => (
                                    <div
                                        key={day}
                                        className="border-l border-hairline p-[3px]"
                                        style={{ width: dayWidth }}
                                    >
                                        {day === 4 ? (
                                            <span className="block h-[22px] truncate rounded-row bg-tint-grey px-1.5 py-[3px] text-small font-medium">
                                                New Year’s Day
                                            </span>
                                        ) : null}
                                    </div>
                                ))}
                            </div>
                        )}
                        <div
                            className="relative flex border-t border-hairline"
                            style={{ height: BODY_HEIGHT + 1, padding: `0 ${tier.pad}px` }}
                        >
                            <div className="relative flex-none" style={{ width: tier.gut }}>
                                {Array.from({ length: HOURS - 1 }, (_, i) => (
                                    <span
                                        key={i}
                                        className="absolute right-2 text-small text-secondary"
                                        style={{ top: (i + 1) * HOUR_HEIGHT - 8 }}
                                    >
                                        {clock(FIRST_MINUTE + (i + 1) * 60)}
                                    </span>
                                ))}
                            </div>
                            <div
                                className="pointer-events-none absolute inset-y-0 right-0"
                                style={{ left: tier.pad + tier.gut }}
                            >
                                {Array.from({ length: HOURS - 1 }, (_, i) => (
                                    <i
                                        key={i}
                                        className="absolute inset-x-0 h-px bg-hairline"
                                        style={{ top: (i + 1) * HOUR_HEIGHT }}
                                    />
                                ))}
                            </div>
                            {tier.days.map((day) => (
                                <div
                                    key={day}
                                    className="relative flex-none border-l border-hairline"
                                    style={{ width: dayWidth }}
                                >
                                    {SAMPLE_ITEMS.filter((item) => item.day === day).map((item) =>
                                        phone ? (
                                            <PhoneBlock
                                                key={item.title + item.startMinute}
                                                item={item}
                                                className="inset-x-[3px]"
                                                style={{
                                                    top: y(item.startMinute),
                                                    height: y(item.endMinute) - y(item.startMinute),
                                                }}
                                            />
                                        ) : (
                                            <PictureItem key={item.title + item.startMinute} item={item} />
                                        ),
                                    )}
                                </div>
                            ))}
                        </div>
                    </div>
                </div>
            </div>
        </div>
    );
}

function PictureItem({ item }: { item: SampleItem }) {
    const top = y(item.startMinute);
    const height = y(item.endMinute) - top;
    const base = 'absolute inset-x-[3px] overflow-hidden rounded-row px-1.5 py-1 text-small';

    return (
        <div className={`${base} ${tintOf(item)}`} style={{ top, height }}>
            <span className="block truncate font-medium">
                {item.kind === 'task' ? (
                    <span className="mr-1.5 inline-block h-[11px] w-[11px] rounded-check border-[1.5px] border-text/75 align-[-1px]" />
                ) : null}
                {item.title}
            </span>
            {height >= 40 ? <span className="block truncate">{range(item)}</span> : null}
        </div>
    );
}

function PictureSidebar() {
    const row = 'flex h-[30px] items-center gap-2 rounded-row px-2 font-medium text-secondary';

    return (
        <aside className="flex w-60 flex-none flex-col gap-0.5 border-r border-white/5 bg-sidebar p-2">
            <div className="mb-1.5 flex h-[34px] items-center gap-2 px-2 font-medium">
                <span className="grid h-5 w-5 place-items-center rounded-tag bg-tint-grey text-small font-semibold">
                    S
                </span>
                <span className="whitespace-nowrap">Sam’s {BRAND_NAME}</span>
                <Icon name="chevron-down" size={14} className="text-faint" />
            </div>
            <div className="px-2 pb-1 pt-4 text-small font-medium text-secondary">Private</div>
            <div className={`${row} bg-selected text-text`}>
                <Icon name="calendar" className="text-text" />
                Calendar
            </div>
            <div className={row}>
                <Icon name="check-square" className="text-faint" />
                Tasks
            </div>
            <div className="flex-1" />
            <div className={row}>
                <Icon name="settings" className="text-faint" />
                Settings
            </div>
        </aside>
    );
}
