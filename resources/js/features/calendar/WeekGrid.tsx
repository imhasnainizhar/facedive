import { useLayoutEffect, useRef } from 'react';
import type { MouseEvent } from 'react';
import { Icon, cx } from '@/components/ui';
import { TaskCheckbox } from './Checkbox';
import { clock, dayOfMonth, MINUTES_PER_DAY, shortDate, weekdayName } from './dates';
import type { IsoDate } from './dates';
import type { ItemKind } from './kinds';
import { MIN_DRAWN_MINUTES } from './placement';
import type { DayColumn, Placed } from './placement';
import { TAG_TINT } from './tints';
import type { Wall } from './zone';
import type { Task } from '@/types';

export const HOUR_PX = 56;
const OPEN_AT_HOUR = 8;
const GUTTER = 'grid grid-cols-[56px_minmax(0,1fr)]';

type Props = {
    columns: readonly DayColumn[];
    today: IsoDate;
    /** The wall clock now in the person's zone; null until the page is in the browser. */
    now: Wall | null;
    /** The item open in the panel. */
    selected: { kind: ItemKind; id: string } | null;
    onSlot: (date: IsoDate, minute: number) => void;
    onOpen: (placed: Pick<Placed, 'kind' | 'id'>) => void;
    onOpenTask: (task: Task) => void;
    onToggle: (id: string) => void;
    isDone: (id: string) => boolean;
};

function blockLook(item: Placed): string {
    if (item.kind === 'event') return 'bg-white/[.09]';
    if (item.done) return 'bg-white/[.05]';
    return item.tag === null ? 'bg-tint-grey' : TAG_TINT[item.tag];
}

function describe(item: Placed, date: IsoDate): string {
    return `${item.kindName}: ${item.title}${item.done ? ', done' : ''}, ${shortDate(date)} ${clock(item.startMinute)} to ${clock(item.endMinute)}`;
}

function Block({
    item,
    date,
    selected,
    onOpen,
    onToggle,
}: { item: Placed; date: IsoDate; selected: boolean } & Pick<Props, 'onOpen' | 'onToggle'>) {
    const drawn = Math.max(item.endMinute - item.startMinute, MIN_DRAWN_MINUTES);
    const height = (drawn / 60) * HOUR_PX - 2;
    const showTime = height >= 52;
    const lines = Math.max(1, Math.floor((height - 8 - (showTime ? 16 : 0)) / 16));
    const width = 100 / item.lanes;

    return (
        <div
            className={cx(
                'group absolute overflow-hidden rounded-row text-[13px] leading-4 hover:brightness-[1.14]',
                blockLook(item),
                selected && 'ring-[1.5px] ring-white/40',
            )}
            style={{
                top: (item.startMinute / 60) * HOUR_PX + 1,
                height,
                left: `calc(${item.lane * width}% + 2px)`,
                width: `calc(${width}% - 4px)`,
                zIndex: 1,
            }}
        >
            <button
                type="button"
                aria-label={describe(item, date)}
                onClick={() => onOpen(item)}
                className="absolute inset-0 rounded-[inherit] focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text"
            />
            <div className="pointer-events-none flex items-start gap-1.5 px-1.5 py-1">
                {item.kind === 'task' ? (
                    <TaskCheckbox
                        done={item.done}
                        title={item.title}
                        onToggle={() => onToggle(item.id)}
                        className="pointer-events-auto -mx-[3px] -mt-0.5 size-5"
                    />
                ) : (
                    <Icon
                        name={item.kindName === 'Event' ? 'calendar' : 'refresh'}
                        size={13}
                        className="mt-0.5 shrink-0 text-text/80"
                    />
                )}
                <div className="min-w-0 flex-1">
                    <div
                        className={cx(
                            'overflow-hidden break-words font-medium',
                            item.done ? 'text-secondary line-through' : 'text-text',
                        )}
                        style={{ display: '-webkit-box', WebkitBoxOrient: 'vertical', WebkitLineClamp: lines }}
                    >
                        {item.title}
                    </div>
                    {showTime ? (
                        <div className={cx('text-small tabular-nums', item.done ? 'text-secondary' : 'text-text')}>
                            {clock(item.startMinute)}–{clock(item.endMinute)}
                        </div>
                    ) : null}
                </div>
            </div>
        </div>
    );
}

export function WeekGrid({ columns, today, now, selected, onSlot, onOpen, onOpenTask, onToggle, isDone }: Props) {
    const scroller = useRef<HTMLDivElement>(null);
    const hasAllDay = columns.some((column) => column.allDay.length > 0);

    // The day is all there to scroll to; it opens with 08:00 at the top.
    useLayoutEffect(() => {
        if (scroller.current !== null) scroller.current.scrollTop = OPEN_AT_HOUR * HOUR_PX - 16;
    }, []);

    function slotClicked(event: MouseEvent<HTMLButtonElement>, date: IsoDate) {
        const box = event.currentTarget.getBoundingClientRect();
        // A key press has no pointer position: it starts the task at 09:00.
        const minute =
            event.detail === 0
                ? 540
                : Math.floor(
                      Math.max(0, Math.min(MINUTES_PER_DAY - 15, ((event.clientY - box.top) / HOUR_PX) * 60)) / 15,
                  ) * 15;
        onSlot(date, minute);
    }

    return (
        <div ref={scroller} className="relative min-h-[420px] flex-1 overflow-auto" tabIndex={-1}>
            <div className="min-w-[1050px] pb-3">
                <div className="sticky top-0 z-20 bg-page">
                    <div className={cx(GUTTER, 'border-y border-hairline')}>
                        <div className="sticky left-0 z-10 bg-page" />
                        <div className="grid grid-cols-7">
                            {columns.map(({ date }) => {
                                const isToday = date === today;
                                return (
                                    <div
                                        key={date}
                                        className="flex flex-col items-start gap-0.5 border-l border-hairline py-2 pl-2.5 pr-2"
                                    >
                                        <span className="text-small font-medium text-secondary">
                                            {weekdayName(date)}
                                        </span>
                                        <span
                                            aria-current={isToday ? 'date' : undefined}
                                            className={cx(
                                                'text-body tabular-nums',
                                                isToday
                                                    ? '-ml-1 grid size-7 place-items-center rounded-full bg-accent-fill font-semibold text-white'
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
                    {hasAllDay ? (
                        <div className={cx(GUTTER, 'border-b border-hairline')}>
                            <div className="sticky left-0 z-10 bg-page px-2 py-1.5 text-right text-small text-secondary">
                                All day
                            </div>
                            <div className="grid grid-cols-7">
                                {columns.map(({ date, allDay }) => (
                                    <ul
                                        key={date}
                                        className="flex min-w-0 flex-col gap-0.5 border-l border-hairline p-1"
                                    >
                                        {allDay.map((task) => {
                                            const done = isDone(task.id);
                                            return (
                                                <li
                                                    key={task.id}
                                                    className={cx(
                                                        'relative flex min-h-6 items-center gap-1.5 rounded-row px-1.5 text-[13px] leading-4 hover:brightness-[1.14]',
                                                        done
                                                            ? 'bg-white/[.05]'
                                                            : task.tag === null
                                                              ? 'bg-tint-grey'
                                                              : TAG_TINT[task.tag],
                                                    )}
                                                >
                                                    <button
                                                        type="button"
                                                        aria-label={`Task: ${task.title}${done ? ', done' : ''}, ${shortDate(date)}, all day`}
                                                        onClick={() => onOpenTask(task)}
                                                        className="absolute inset-0 rounded-[inherit] focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text"
                                                    />
                                                    <TaskCheckbox
                                                        done={done}
                                                        title={task.title}
                                                        onToggle={() => onToggle(task.id)}
                                                        className="size-5"
                                                    />
                                                    <span
                                                        className={cx(
                                                            'min-w-0 flex-1 break-words py-1 font-medium',
                                                            done ? 'text-secondary line-through' : 'text-text',
                                                        )}
                                                    >
                                                        {task.title}
                                                    </span>
                                                </li>
                                            );
                                        })}
                                    </ul>
                                ))}
                            </div>
                        </div>
                    ) : null}
                </div>

                <div className={GUTTER}>
                    <div className="sticky left-0 z-10 bg-page" style={{ height: 24 * HOUR_PX }}>
                        {Array.from({ length: 23 }, (_, index) => index + 1).map((hour) => (
                            <span
                                key={hour}
                                className="absolute left-0 w-12 -translate-y-1/2 bg-page text-right text-small tabular-nums text-secondary"
                                style={{ top: hour * HOUR_PX }}
                            >
                                {clock(hour * 60)}
                            </span>
                        ))}
                    </div>
                    <div className="relative" style={{ height: 24 * HOUR_PX }}>
                        {Array.from({ length: 24 }, (_, hour) => (
                            <div
                                key={hour}
                                aria-hidden="true"
                                className="absolute inset-x-0 border-t border-hairline"
                                style={{ top: hour * HOUR_PX }}
                            />
                        ))}
                        <div className="absolute inset-0 grid grid-cols-7">
                            {columns.map(({ date, placed }) => (
                                <div
                                    key={date}
                                    role="group"
                                    aria-label={shortDate(date)}
                                    className="relative border-l border-hairline"
                                >
                                    <button
                                        type="button"
                                        aria-label={`New task on ${shortDate(date)}`}
                                        onClick={(event) => slotClicked(event, date)}
                                        className="absolute inset-0 cursor-cell hover:bg-white/[.02] focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text"
                                    />
                                    {placed.map((item) => (
                                        <Block
                                            key={item.key}
                                            item={item}
                                            date={date}
                                            selected={
                                                selected !== null &&
                                                selected.kind === item.kind &&
                                                selected.id === item.id
                                            }
                                            onOpen={onOpen}
                                            onToggle={onToggle}
                                        />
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
                            ))}
                        </div>
                    </div>
                </div>
            </div>
        </div>
    );
}
