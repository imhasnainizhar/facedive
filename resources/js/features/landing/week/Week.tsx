// The app's week calendar, drawn from sample data. The grid and each kind of item are separate planes, so a scene can
// pull them apart in depth.
import { Icon } from '@/components/ui/Icon';
import { clock } from '@/features/calendar/dates';
import { layoutLanes } from '@/features/calendar/placement';
import type { ReactNode } from 'react';
import { FIRST_MINUTE, HOURS, LAYER_OF, TODAY_INDEX, WEEK, WEEK_RANGE } from '../sample';
import type { Layer, SampleItem } from '../sample';
import { Block } from './Block';
import type { Placed } from './Block';
import { PhoneStrip } from './PhoneStrip';

export type WeekItem = SampleItem & { key: string; fresh?: boolean; arrive?: number };

const BAR = 48;
const DAYS_ROW = 56;
const LAYERS: readonly Layer[] = ['tasks', 'events', 'runs'];

type Props = {
    items: readonly WeekItem[];
    days: readonly number[];
    hourHeight?: number;
    hours?: number;
    onChooseDay?: (day: number) => void;
    column?: (day: number) => ReactNode;
    className?: string;
    /** A header of another height in place of the plain one. */
    bar?: { height: number; content: ReactNode };
};

export function Week(props: Props) {
    const { items, days, hourHeight = 48, hours = HOURS, onChooseDay, column, className = '', bar } = props;
    const barHeight = bar?.height ?? BAR;
    const phone = days.length === 1;
    const gutter = phone ? 44 : 52;
    const height = hourHeight * hours;
    const placed: Placed[][] = days.map((day) => layoutLanes(items.filter((item) => item.day === day)));
    const plane = { top: barHeight + DAYS_ROW + 1, left: gutter, height };

    return (
        <div className={`l-3d relative text-left text-ui tabular-nums text-text ${className}`}>
            <div data-layer="grid" className="l-raised relative rounded-card bg-page">
                {bar ? (
                    bar.content
                ) : (
                    <div className="flex items-center gap-2 px-3" style={{ height: BAR }}>
                        <Icon name="calendar" size={16} className="flex-none text-faint" />
                        <span className="font-semibold">My week</span>
                        <span className="min-w-0 flex-1 truncate text-secondary">{WEEK_RANGE}</span>
                        <span className="flex h-7 flex-none items-center gap-1 rounded-row bg-accent-fill px-2.5 font-medium text-accent-on">
                            <Icon name="plus" size={14} />
                            New
                        </span>
                    </div>
                )}
                {phone ? (
                    <div className="px-2" style={{ height: DAYS_ROW }}>
                        <PhoneStrip chosen={days[0] ?? TODAY_INDEX} onChoose={onChooseDay} />
                    </div>
                ) : (
                    <div className="flex" style={{ height: DAYS_ROW, paddingLeft: gutter }}>
                        {days.map((day) => (
                            <div key={day} className="flex min-w-0 flex-1 flex-col items-center justify-center gap-0.5">
                                <span className="text-small font-medium text-secondary">{WEEK[day]?.name}</span>
                                <span
                                    className={`grid size-[26px] place-items-center rounded-full font-medium ${day === TODAY_INDEX ? 'bg-accent-fill font-semibold text-accent-on' : ''}`}
                                >
                                    {WEEK[day]?.num}
                                </span>
                            </div>
                        ))}
                    </div>
                )}
                <div className="relative flex border-t border-hairline" style={{ height }}>
                    <div className="relative flex-none" style={{ width: gutter }}>
                        {Array.from({ length: hours - 1 }, (_, i) => (
                            <span
                                key={i}
                                className="absolute right-2 text-small text-secondary"
                                style={{ top: (i + 1) * hourHeight - 8 }}
                            >
                                {clock(FIRST_MINUTE + (i + 1) * 60)}
                            </span>
                        ))}
                    </div>
                    <div className="pointer-events-none absolute inset-y-0 right-0" style={{ left: gutter }}>
                        {Array.from({ length: hours - 1 }, (_, i) => (
                            <i
                                key={i}
                                className="absolute inset-x-0 h-px bg-hairline"
                                style={{ top: (i + 1) * hourHeight }}
                            />
                        ))}
                    </div>
                    {days.map((day) => (
                        <div key={day} className="min-w-0 flex-1 border-l border-hairline" />
                    ))}
                </div>
            </div>
            {LAYERS.map((layer) => (
                <div key={layer} data-layer={layer} className="pointer-events-none absolute right-0" style={plane}>
                    <div className="absolute inset-0 flex">
                        {days.map((day, index) => (
                            <div key={day} className="relative min-w-0 flex-1">
                                {placed[index]
                                    ?.filter((item) => LAYER_OF[item.kind] === layer)
                                    .map((item) => (
                                        <Block
                                            key={item.key}
                                            item={item}
                                            firstMinute={FIRST_MINUTE}
                                            hourHeight={hourHeight}
                                            wide={phone}
                                        />
                                    ))}
                            </div>
                        ))}
                    </div>
                </div>
            ))}
            {column ? (
                <div className="absolute right-0 flex" style={plane}>
                    {days.map((day) => (
                        <div key={day} className="relative min-w-0 flex-1">
                            {column(day)}
                        </div>
                    ))}
                </div>
            ) : null}
        </div>
    );
}
