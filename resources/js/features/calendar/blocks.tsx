// How an item is drawn on the week: a block in the hours, a chip in the all-day row, or a row behind "+N".

import type { CSSProperties } from 'react';
import { Icon, Menu, cx } from '@/components/ui';
import type { MenuItem } from '@/components/ui';
import { RunMark } from '@/features/runs/RunBlock';
import { runWord } from '@/features/runs/state';
import { TaskCheckbox } from './Checkbox';
import { clock, MINUTES_PER_DAY, shortDate } from './dates';
import type { IsoDate } from './dates';
import type { ItemRef } from './kinds';
import { MIN_DRAWN_MINUTES } from './placement';
import type { DayItem, Placed } from './placement';

export const HOUR_PX = 56;
const LINE_PX = 16;
const MAX_LANE_TITLE_LINES = 3;

export type ItemActions = {
    selected: ItemRef | null;
    onOpen: (item: ItemRef) => void;
    onToggle: (id: string) => void;
};

type ItemProps<T extends DayItem> = ItemActions & {
    item: T;
    date: IsoDate;
    lifted?: boolean;
    movable?: boolean;
};

// The ring is around the item, on the page: the accent on a tag's tint is under 3:1 (NF-CAL-07).
const SURFACE =
    'text-small hover:brightness-[1.14] rounded-row has-[>button:first-child:focus-visible]:outline-2 has-[>button:first-child:focus-visible]:outline-offset-1 has-[>button:first-child:focus-visible]:outline-accent-text';
const OPEN_AREA = 'absolute inset-0 rounded-[inherit] outline-none';
// A finger gets 44 pixels without the box moving: the negative margins give the extra back.
const CHECKBOX =
    'pointer-events-auto size-5 -mx-[3px] focus-visible:outline-text! focus-visible:outline-offset-[-1px]! pointer-coarse:-mx-[15px]';

export const isWholeDay = ({ startMinute, endMinute }: DayItem) => startMinute === 0 && endMinute === MINUTES_PER_DAY;

/** Where an item sits in the hours, in pixels. */
export function verticalOf({ startMinute, endMinute }: Pick<DayItem, 'startMinute' | 'endMinute'>): {
    top: number;
    height: number;
} {
    const height = (Math.max(endMinute - startMinute, MIN_DRAWN_MINUTES) / 60) * HOUR_PX - 2;
    return { top: (startMinute / 60) * HOUR_PX + 1, height };
}

function describe(item: DayItem, date: IsoDate): string {
    // A reported schedule has a time but no length.
    if (item.reported !== undefined) return `${item.reported}, ${shortDate(date)}, ${clock(item.startMinute)}`;
    const when = isWholeDay(item) ? 'all day' : `${clock(item.startMinute)} to ${clock(item.endMinute)}`;
    return `${item.kindName}: ${item.title}${item.done ? ', done' : ''}, ${shortDate(date)}, ${when}`;
}

function isSelected(item: ItemRef, selected: ItemRef | null): boolean {
    return selected !== null && selected.kind === item.kind && selected.id === item.id;
}

export function Block({
    item,
    date,
    selected,
    onOpen,
    onToggle,
    lifted,
    movable,
    resizable,
}: ItemProps<Placed & { besideMore: boolean }> & { resizable: boolean }) {
    const { top, height } = verticalOf(item);
    const padding = height < LINE_PX + 6 ? 0 : 3;
    const fits = Math.max(1, Math.floor((height - 2 * padding) / LINE_PX));
    // Side by side, a long title would wrap in a narrow lane for a dozen lines; the hover title has all of it.
    const lines = item.lanes > 1 ? Math.min(fits, MAX_LANE_TITLE_LINES) : fits;
    const showTime = fits >= 3;
    const room = item.besideMore ? '(100% - var(--more-width))' : '100%';
    const style: CSSProperties & Record<`--${string}`, number> = {
        top,
        height,
        left: `calc(${room} * ${item.lane / item.lanes} + 2px)`,
        width: `calc(${room} / ${item.lanes} - 4px)`,
        paddingBlock: padding,
        '--lines': showTime ? Math.min(lines, fits - 1) : lines,
        '--narrow-lines': lines,
    };

    return (
        <div
            data-grab={item.key}
            className={cx(
                'group absolute z-[1] overflow-hidden @container',
                SURFACE,
                item.look,
                isSelected(item, selected) && 'ring-[1.5px] ring-white/40',
                lifted && 'opacity-40',
            )}
            style={style}
        >
            <button
                type="button"
                aria-label={describe(item, date)}
                title={describe(item, date)}
                onClick={() => onOpen(item)}
                className={cx(OPEN_AREA, movable && 'cursor-grab')}
            />
            <div className="pointer-events-none flex items-start gap-1.5 px-1.5 @max-[96px]:px-1">
                <span className="contents @max-[96px]:hidden">
                    {item.run !== undefined ? (
                        <RunMark run={item.run} className="mt-px" />
                    ) : item.icon === null ? (
                        <TaskCheckbox
                            done={item.done}
                            title={item.title}
                            onToggle={() => onToggle(item.id)}
                            className={cx(CHECKBOX, '-my-0.5 pointer-coarse:-my-3.5')}
                        />
                    ) : (
                        <Icon name={item.icon} size={13} className="mt-px shrink-0 text-text/80" />
                    )}
                </span>
                <div className="min-w-0 flex-1">
                    <div
                        className={cx(
                            'overflow-hidden font-medium wrap-anywhere [-webkit-box-orient:vertical] [-webkit-line-clamp:var(--lines)] [display:-webkit-box] @max-[120px]:[-webkit-line-clamp:var(--narrow-lines)]',
                            item.done ? 'text-secondary line-through' : 'text-text',
                        )}
                    >
                        {item.icon === null ? null : (
                            <Icon name={item.icon} size={11} className="mr-1 hidden align-[-1px] @max-[96px]:inline" />
                        )}
                        {item.reported ?? item.title}
                    </div>
                    {showTime ? (
                        <div
                            className={cx(
                                'truncate tabular-nums @max-[120px]:hidden',
                                item.done ? 'text-secondary' : 'text-text',
                            )}
                        >
                            {item.kind === 'suggestion'
                                ? 'Suggested'
                                : `${clock(item.startMinute)}–${clock(item.endMinute)}`}
                        </div>
                    ) : null}
                </div>
            </div>
            {resizable ? (
                // A press without a drag opens the item, so a short block loses nothing to its edge.
                <div
                    data-edge
                    aria-hidden="true"
                    onClick={() => onOpen(item)}
                    className="absolute inset-x-0 bottom-0 z-[3] h-1.5 cursor-ns-resize"
                >
                    <span className="mx-auto mt-0.5 block h-0.5 w-4 rounded-full bg-secondary opacity-0 group-hover:opacity-100" />
                </div>
            ) : null}
        </div>
    );
}

export function AllDayChip({ item, date, selected, onOpen, onToggle, lifted, movable }: ItemProps<DayItem>) {
    return (
        <li
            data-grab={item.key}
            className={cx(
                'relative flex h-6 items-center gap-1.5 px-1.5 pointer-coarse:h-11',
                SURFACE,
                item.look,
                isSelected(item, selected) && 'ring-[1.5px] ring-white/40',
                lifted && 'opacity-40',
            )}
        >
            <button
                type="button"
                aria-label={describe(item, date)}
                title={describe(item, date)}
                onClick={() => onOpen(item)}
                className={cx(OPEN_AREA, movable && 'cursor-grab')}
            />
            {item.icon === null ? (
                <TaskCheckbox
                    done={item.done}
                    title={item.title}
                    onToggle={() => onToggle(item.id)}
                    className={CHECKBOX}
                />
            ) : (
                <Icon name={item.icon} size={13} className="shrink-0 text-text/80" />
            )}
            <span className={cx('truncate font-medium', item.done ? 'text-secondary line-through' : 'text-text')}>
                {item.title}
            </span>
            {item.startMinute > 0 ? (
                <span className="shrink-0 tabular-nums text-text">{clock(item.startMinute)}</span>
            ) : null}
        </li>
    );
}

/** One row per item. Two that read the same get a number: the menu tells its rows apart by their words. */
function menuRows(items: readonly DayItem[], onOpen: ItemActions['onOpen']): MenuItem[] {
    const seen = new Map<string, number>();
    return items.map((item) => {
        const time = item.startMinute > 0 ? `${clock(item.startMinute)} ` : '';
        const state = item.kind === 'suggestion' ? ' (suggested)' : item.done ? ' (done)' : '';
        const note = item.run === undefined ? state : ` (${runWord(item.run)})`;
        const words = `${time}${item.reported ?? item.title}${note}`;
        const count = (seen.get(words) ?? 0) + 1;
        seen.set(words, count);
        const icon = item.icon ?? (item.done ? 'check' : null);
        return {
            label: count === 1 ? words : `${words} (${count})`,
            ...(icon === null ? {} : { icon }),
            onSelect: () => onOpen(item),
        };
    });
}

/** "+N": the items with no room of their own, one press away. */
export function MoreItems({
    items,
    where,
    align,
    wide = false,
    onOpen,
}: {
    items: readonly DayItem[];
    /** The day, and the time if it has one, for screen readers. */
    where: string;
    align: 'start' | 'end';
    wide?: boolean;
    onOpen: ItemActions['onOpen'];
}) {
    return (
        <Menu
            compact
            label={`+${items.length} more, ${where}`}
            align={align}
            triggerClassName={wide ? 'px-1.5 text-secondary' : 'justify-center bg-selected text-text'}
            trigger={wide ? `+${items.length} more` : `+${items.length}`}
            items={menuRows(items, onOpen)}
        />
    );
}
