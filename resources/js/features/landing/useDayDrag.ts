// The demo's mouse and pen: press an item and drag to move it, or drag down empty time to choose a stretch. A tap or a
// click on empty time chooses an hour, so a finger can still scroll the page.
import { useEffect, useRef, useState } from 'react';
import type { MouseEvent, PointerEvent } from 'react';
import { clock } from '@/features/calendar/dates';
import { dropped, STEP } from '@/features/calendar/drag';
import { selectedRange } from '@/features/calendar/select';
import { clamp } from '@/lib/math';
import { DATES, FIRST_MINUTE, HOURS } from './sample';
import type { WeekItem } from './week/Week';

const LAST_MINUTE = FIRST_MINUTE + HOURS * 60;

export type Times = Pick<WeekItem, 'key' | 'startMinute' | 'endMinute'>;

type Held = { pointerId: number; column: HTMLElement; anchor: number } & (
    | { item: null; from: number; to: number; dragged: boolean }
    | { item: WeekItem; times: Times }
);

/** Where the app would drop `item` for a drag from the minute `at` to the minute `to` of its own day. */
function movedTo(item: WeekItem, at: number, to: number): Times {
    const date = DATES[item.day] ?? '';
    const length = item.endMinute - item.startMinute;
    const task = {
        id: item.key,
        title: item.title,
        status: 'todo' as const,
        dueOn: date,
        startMinute: item.startMinute,
        durationMinutes: length,
        tag: item.tag,
        doneAt: null,
        files: [],
    };
    const next = dropped(
        { subject: { kind: 'task', item: task }, mode: 'move', from: 'hours', at: { date, minute: at } },
        { date, minute: to, over: 'hours' },
        'UTC',
    );
    const wanted = next.kind === 'task' ? (next.item.startMinute ?? item.startMinute) : item.startMinute;
    const startMinute = clamp(wanted, FIRST_MINUTE, LAST_MINUTE - length);

    return { key: item.key, startMinute, endMinute: startMinute + length };
}

function itemUnder(column: HTMLElement, x: number, y: number, items: readonly WeekItem[]): WeekItem | undefined {
    const block = Array.from(column.closest('section')?.querySelectorAll<HTMLElement>('[data-item]') ?? []).find(
        (element) => {
            const box = element.getBoundingClientRect();
            return x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;
        },
    );
    return items.find((item) => item.key === block?.dataset.item);
}

type Options = {
    hourHeight: number;
    items: readonly WeekItem[];
    onSelect: (day: number, from: number, to: number) => void;
    onMove: (item: WeekItem, times: Times) => void;
};

export function useDayDrag({ hourHeight, items, onSelect, onMove }: Options) {
    const drag = useRef<Held | null>(null);
    const touch = useRef(false);
    /** Where the item being dragged would be dropped. */
    const [moving, setMoving] = useState<Times | null>(null);

    function minuteAt(column: HTMLElement, clientY: number): number {
        const y = clientY - column.getBoundingClientRect().top;
        return clamp(FIRST_MINUTE + (y / hourHeight) * 60, FIRST_MINUTE, LAST_MINUTE);
    }

    function ghost(column: HTMLElement, range: { from: number; to: number } | null) {
        const box = column.querySelector<HTMLElement>('[data-ghost]');
        if (!box) return;
        box.hidden = range === null;
        if (!range) return;
        box.style.top = `${((range.from - FIRST_MINUTE) * hourHeight) / 60}px`;
        box.style.height = `${((range.to - range.from) * hourHeight) / 60}px`;
        box.textContent = `${clock(range.from)}–${clock(range.to)}`;
    }

    function cancel() {
        if (drag.current) {
            ghost(drag.current.column, null);
            drag.current.column.style.cursor = '';
        }
        drag.current = null;
        setMoving(null);
    }

    useEffect(() => {
        const escape = (event: KeyboardEvent) => {
            if (event.key === 'Escape') cancel();
        };
        window.addEventListener('keydown', escape);
        return () => window.removeEventListener('keydown', escape);
    });

    const hour = (day: number, at: number) => {
        const from = Math.min(Math.floor(at / STEP) * STEP, LAST_MINUTE - 60);
        onSelect(day, from, from + 60);
    };

    const column = (day: number) => ({
        onPointerDown(event: PointerEvent<HTMLElement>) {
            touch.current = event.pointerType === 'touch';
            if (touch.current || event.button !== 0) return;
            event.preventDefault();
            const element = event.currentTarget;
            const anchor = Math.min(minuteAt(element, event.clientY), LAST_MINUTE - 1);
            const press = { pointerId: event.pointerId, column: element, anchor };
            const item = itemUnder(element, event.clientX, event.clientY, items);
            element.setPointerCapture(event.pointerId);
            if (item) {
                element.style.cursor = 'grabbing';
                drag.current = { ...press, item, times: movedTo(item, anchor, anchor) };
                return;
            }
            const from = Math.floor(anchor / STEP) * STEP;
            drag.current = { ...press, item: null, from, to: from + STEP, dragged: false };
            ghost(element, drag.current);
        },
        onPointerMove(event: PointerEvent<HTMLElement>) {
            const held = drag.current;
            if (!held) {
                const over = itemUnder(event.currentTarget, event.clientX, event.clientY, items);
                event.currentTarget.style.cursor = over ? 'grab' : '';
                return;
            }
            if (held.pointerId !== event.pointerId) return;
            const at = minuteAt(held.column, event.clientY);
            if (held.item) {
                held.times = movedTo(held.item, held.anchor, at);
                setMoving(held.times);
                return;
            }
            const date = DATES[day] ?? '';
            const range = selectedRange({ date, minute: held.anchor }, at);
            held.from = range.startMinute;
            held.to = range.startMinute + range.durationMinutes;
            held.dragged ||= Math.floor(at / STEP) !== Math.floor(held.anchor / STEP);
            ghost(held.column, held);
        },
        onPointerUp(event: PointerEvent<HTMLElement>) {
            const held = drag.current;
            if (held?.pointerId !== event.pointerId) return;
            cancel();
            if (held.item) {
                if (held.times.startMinute !== held.item.startMinute) onMove(held.item, held.times);
            } else if (held.dragged) onSelect(day, held.from, held.to);
            else hour(day, held.anchor);
        },
        onPointerCancel: cancel,
        // A tap ends in a click and a scroll does not.
        onClick(event: MouseEvent<HTMLElement>) {
            const element = event.currentTarget;
            if (!touch.current || itemUnder(element, event.clientX, event.clientY, items)) return;
            hour(day, minuteAt(element, event.clientY));
        },
    });

    return { column, moving };
}
