// Laid out by buildWeek, so an event over midnight shows both of its parts.

import { cx } from '@/components/ui';
import { isWholeDay, verticalOf } from './blocks';
import { clock, weekStartOf } from './dates';
import type { IsoDate } from './dates';
import type { Subject } from './drag';
import { buildWeek } from './placement';
import type { DayColumn, DayItem } from './placement';

export type Ghosts = ReadonlyMap<IsoDate, DayColumn>;

export function ghostsOf(subject: Subject, shownDate: IsoDate, timeZone: string): Ghosts {
    const week = buildWeek({
        weekStart: weekStartOf(shownDate),
        tasks: subject.kind === 'task' ? [subject.item] : [],
        events: subject.kind === 'event' ? [subject.item] : [],
        timeZone,
    });
    return new Map(week.map((column) => [column.date, column]));
}

const SURFACE = 'pointer-events-none overflow-hidden rounded-row bg-popover text-small ring-1 ring-white/50';

/** Under this a block is too short for two lines. */
const TWO_LINES_PX = 36;

function timeOf(item: DayItem): string | null {
    return isWholeDay(item) ? null : `${clock(item.startMinute)}–${clock(item.endMinute)}`;
}

export function Ghost({ item }: { item: DayItem }) {
    const { top, height } = verticalOf(item);
    const short = height < TWO_LINES_PX;
    return (
        <div
            aria-hidden="true"
            data-ghost
            data-testid="drag-ghost"
            className={cx(SURFACE, 'absolute inset-x-0.5 z-[5]')}
            style={{ top, height }}
        >
            <div className={cx('flex h-full px-1.5', item.look, short ? 'items-center gap-1.5' : 'flex-col py-[3px]')}>
                <span className={cx('font-medium tabular-nums text-text', short ? 'shrink-0' : 'truncate')}>
                    {timeOf(item)}
                </span>
                <span className="truncate text-text">{item.title}</span>
            </div>
        </div>
    );
}

export function GhostChip({ item }: { item: DayItem }) {
    const time = timeOf(item);
    return (
        <li aria-hidden="true" data-ghost data-testid="drag-ghost" className={SURFACE}>
            <div className={cx('flex h-6 items-center gap-1.5 px-1.5', item.look)}>
                <span className="truncate font-medium text-text">{item.title}</span>
                {time === null ? null : <span className="shrink-0 tabular-nums text-text">{time}</span>}
            </div>
        </li>
    );
}
