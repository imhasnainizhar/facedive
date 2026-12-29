import { useMemo, useRef } from 'react';
import type { MouseEvent } from 'react';
import { cx } from '@/components/ui';
import { AllDayChip, Block, HOUR_PX, MoreItems } from './blocks';
import type { ItemActions } from './blocks';
import { clock, dayOfMonth, DEFAULT_START_MINUTE, MINUTES_PER_DAY, shortDate, weekdayName } from './dates';
import type { IsoDate } from './dates';
import { canMove, canResize, subjectOf } from './drag';
import type { Drop, Find, Grab } from './drag';
import { Ghost, GhostChip, ghostsOf, RangeBlock } from './DragGhost';
import type { Ghosts } from './DragGhost';
import { fitLanes } from './placement';
import type { DayColumn, DayItem } from './placement';
import { partOn } from './select';
import type { Range } from './select';
import type { Dragging } from './gesture';
import { useDrag } from './useDrag';
import { useShowRange } from './useShowRange';
import type { Wall } from './zone';

const OPEN_AT_HOUR = 8;
const DAY_PX = 24 * HOUR_PX;
const ALL_DAY_ROWS = 3;
const GUTTER_PX = 56;
const GUTTER = 'grid grid-cols-[48px_minmax(0,1fr)] md:grid-cols-[56px_minmax(0,1fr)]';

type Props = ItemActions & {
    /** The seven days of a week, or the one chosen day on a phone. */
    columns: readonly DayColumn[];
    /** How many items may sit side by side. */
    maxLanes: number;
    today: IsoDate;
    /** The wall clock now in the person's zone; null until the page is in the browser. */
    now: Wall | null;
    onSlot: (date: IsoDate, minute: number) => void;
    onSelect: (range: Range) => void;
    selection: Range | null;
    timeZone: string;
    find: Find;
    onDrop: (drop: Drop, mode: Grab['mode'], boxes: readonly DOMRect[]) => void;
};

const isLifted = (item: DayItem, dragging: Dragging | null) =>
    dragging !== null && dragging.subject.kind === item.kind && dragging.subject.item.id === item.id;

function isMovable(item: DayItem, find: Find): boolean {
    const subject = subjectOf(item, find);
    return subject !== null && canMove(subject);
}

/** A menu opens towards the side with room for it. */
function menuSide(index: number, columns: number): 'start' | 'end' {
    return columns === 1 || index >= 5 ? 'end' : 'start';
}

function DayHeads({ columns, today }: Pick<Props, 'columns' | 'today'>) {
    return (
        <div className={cx(GUTTER, 'border-b border-hairline')}>
            <div className="sticky left-0 z-10 bg-page" />
            <div className="grid grid-cols-7">
                {columns.map(({ date }) => {
                    const isToday = date === today;
                    return (
                        <div
                            key={date}
                            className="flex flex-col items-start gap-0.5 border-l border-hairline py-2 pl-2.5 pr-2"
                        >
                            <span className="text-small font-medium text-secondary">{weekdayName(date)}</span>
                            <span
                                aria-current={isToday ? 'date' : undefined}
                                className={cx(
                                    'text-body tabular-nums',
                                    isToday
                                        ? '-ml-1 grid size-7 place-items-center rounded-full bg-accent-fill font-semibold text-accent-on'
                                        : 'font-medium leading-7',
                                )}
                            >
                                {dayOfMonth(date)}
                            </span>
                        </div>
                    );
                })}
            </div>
        </div>
    );
}

function AllDayRow({
    columns,
    ghosts,
    dragging,
    find,
    ...actions
}: Pick<Props, 'columns' | 'find'> & ItemActions & { ghosts: Ghosts | null; dragging: Dragging | null }) {
    const ghostsIn = (date: IsoDate) => ghosts?.get(date)?.allDay ?? [];
    if (columns.every(({ date, allDay }) => allDay.length === 0 && ghostsIn(date).length === 0)) return null;

    return (
        <div className={cx(GUTTER, 'border-b border-hairline')}>
            <div className="sticky left-0 z-10 bg-page py-2 pr-2 text-right text-small text-secondary">All day</div>
            <div className={cx('grid', columns.length > 1 && 'grid-cols-7')}>
                {columns.map(({ date, allDay }, index) => {
                    const shown = allDay.length > ALL_DAY_ROWS ? allDay.slice(0, ALL_DAY_ROWS - 1) : allDay;
                    const hidden = allDay.slice(shown.length);
                    return (
                        <ul key={date} className="flex min-w-0 flex-col gap-0.5 border-l border-hairline p-1">
                            {shown.map((item) => (
                                <AllDayChip
                                    key={item.key}
                                    item={item}
                                    date={date}
                                    lifted={isLifted(item, dragging)}
                                    movable={isMovable(item, find)}
                                    {...actions}
                                />
                            ))}
                            {ghostsIn(date).map((item) => (
                                <GhostChip key={item.key} item={item} />
                            ))}
                            {hidden.length > 0 ? (
                                <li>
                                    <MoreItems
                                        items={hidden}
                                        where={`${shortDate(date)}, all day`}
                                        align={menuSide(index, columns.length)}
                                        wide
                                        onOpen={actions.onOpen}
                                    />
                                </li>
                            ) : null}
                        </ul>
                    );
                })}
            </div>
        </div>
    );
}

function Hours() {
    return (
        <div className="sticky left-0 z-10 bg-page" style={{ height: DAY_PX }}>
            {Array.from({ length: 23 }, (_, index) => index + 1).map((hour) => (
                <span
                    key={hour}
                    className="absolute left-0 w-10 -translate-y-1/2 bg-page text-right text-small tabular-nums text-secondary md:w-12"
                    style={{ top: hour * HOUR_PX }}
                >
                    {clock(hour * 60)}
                </span>
            ))}
        </div>
    );
}

function DayHours({
    column: { date, placed },
    side,
    maxLanes,
    now,
    onSlot,
    timeZone,
    find,
    ghost,
    dragging,
    range,
    selecting,
    ...actions
}: Pick<Props, 'maxLanes' | 'now' | 'onSlot' | 'timeZone' | 'find'> &
    ItemActions & {
        column: DayColumn;
        side: 'start' | 'end';
        ghost: DayColumn | undefined;
        dragging: Dragging | null;
        range: Range | null;
        selecting: boolean;
    }) {
    const { shown, more } = useMemo(() => fitLanes(placed, maxLanes), [placed, maxLanes]);
    const part = range === null ? null : partOn(range, date);

    function slotClicked(event: MouseEvent<HTMLButtonElement>) {
        const box = event.currentTarget.getBoundingClientRect();
        // A key press has no pointer position.
        const minute =
            event.detail === 0
                ? DEFAULT_START_MINUTE
                : Math.floor(
                      Math.max(0, Math.min(MINUTES_PER_DAY - 15, ((event.clientY - box.top) / HOUR_PX) * 60)) / 15,
                  ) * 15;
        onSlot(date, minute);
    }

    return (
        <div
            role="group"
            aria-label={shortDate(date)}
            className="relative border-l border-hairline [--more-width:48px] md:[--more-width:28px]"
        >
            <button
                type="button"
                data-slot={date}
                aria-label={`New task on ${shortDate(date)}`}
                onClick={slotClicked}
                className="absolute inset-0 cursor-cell hover:bg-white/[.02] focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text"
            />
            {shown.map((item) => {
                const subject = subjectOf(item, find);
                return (
                    <Block
                        key={item.key}
                        item={item}
                        date={date}
                        lifted={isLifted(item, dragging)}
                        movable={subject !== null && canMove(subject)}
                        resizable={subject !== null && canResize(subject, date, timeZone)}
                        {...actions}
                    />
                );
            })}
            {ghost?.placed.map((item) => (
                <Ghost key={item.key} item={item} />
            ))}
            {range !== null && part !== null ? (
                <RangeBlock part={part} length={range.durationMinutes} live={selecting} />
            ) : null}
            {more.map(({ startMinute, items }) => (
                <div
                    key={startMinute}
                    className="absolute right-0.5 w-[calc(var(--more-width)-4px)]"
                    style={{ top: Math.min((startMinute / 60) * HOUR_PX + 1, DAY_PX - 44) }}
                >
                    <MoreItems
                        items={items}
                        where={`${shortDate(date)}, ${clock(startMinute)}`}
                        align={side}
                        onOpen={actions.onOpen}
                    />
                </div>
            ))}
            {now !== null && now.date === date ? (
                <div
                    aria-hidden="true"
                    data-testid="now-line"
                    className="pointer-events-none absolute -left-px right-0 z-10 -mt-px h-0.5 bg-accent-text"
                    style={{ top: (now.minute / 60) * HOUR_PX }}
                >
                    <span className="absolute -left-[5px] -top-1 size-2.5 rounded-full bg-accent-text" />
                </div>
            ) : null}
        </div>
    );
}

export function WeekGrid(props: Props) {
    const { columns, maxLanes, today, now, onSlot, onSelect, selection, timeZone, find, onDrop, ...actions } = props;
    const scroller = useRef<HTMLDivElement>(null);
    const header = useRef<HTMLDivElement>(null);
    const hours = useRef<HTMLDivElement>(null);
    const week = columns.length > 1;
    const { dragging, selecting, onPointerDown } = useDrag({
        scroller,
        header,
        hours,
        columns,
        find,
        timeZone,
        onDrop,
        onSelect,
    });
    const shownDate = columns[0]?.date ?? today;
    const ghosts = useMemo(
        () => (dragging === null ? null : ghostsOf(dragging.subject, shownDate, timeZone)),
        [dragging, shownDate, timeZone],
    );

    useShowRange(scroller, hours, selection, shownDate, (box) => {
        box.scrollTop = OPEN_AT_HOUR * HOUR_PX - 16;
        // Where the week is wider than the screen, today starts in view.
        const at = columns.findIndex(({ date }) => date === today);
        box.scrollLeft = (Math.max(0, at - 1) * (box.scrollWidth - GUTTER_PX)) / columns.length;
    });

    return (
        <div
            ref={scroller}
            onPointerDown={onPointerDown}
            data-dragging={selecting === null ? dragging?.mode : 'resize'}
            className="relative min-h-[420px] flex-1 select-none scroll-pt-40 overflow-auto data-[dragging=move]:cursor-grabbing data-[dragging=move]:**:cursor-grabbing! data-[dragging=resize]:cursor-ns-resize data-[dragging=resize]:**:cursor-ns-resize!"
            tabIndex={-1}
        >
            <div className={cx('box-content w-full pb-3', week && 'min-w-[740px]')}>
                <div ref={header} className={cx('sticky top-0 z-20 bg-page', !week && 'border-t border-hairline')}>
                    {week ? <DayHeads columns={columns} today={today} /> : null}
                    <AllDayRow columns={columns} ghosts={ghosts} dragging={dragging} find={find} {...actions} />
                </div>

                <div className={GUTTER}>
                    <Hours />
                    <div ref={hours} className="relative" style={{ height: DAY_PX }}>
                        {Array.from({ length: 24 }, (_, hour) => (
                            <div
                                key={hour}
                                aria-hidden="true"
                                className="absolute inset-x-0 border-t border-hairline"
                                style={{ top: hour * HOUR_PX }}
                            />
                        ))}
                        <div className={cx('absolute inset-0 grid', week && 'grid-cols-7')}>
                            {columns.map((column, index) => (
                                <DayHours
                                    key={column.date}
                                    column={column}
                                    side={menuSide(index, columns.length)}
                                    maxLanes={maxLanes}
                                    now={now}
                                    onSlot={onSlot}
                                    timeZone={timeZone}
                                    find={find}
                                    ghost={ghosts?.get(column.date)}
                                    dragging={dragging}
                                    range={selecting ?? selection}
                                    selecting={selecting !== null}
                                    {...actions}
                                />
                            ))}
                        </div>
                    </div>
                </div>
            </div>
        </div>
    );
}
