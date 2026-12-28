// BH-CAL-16 and 17 (rules/tasks-and-calendar.md): the range selected by a drag over empty time.

import { snap, STEP } from './drag';
import type { Spot } from './drag';
import { addDays, MINUTES_PER_DAY } from './dates';
import type { IsoDate } from './dates';
import type { FormValues } from './form';
import type { ItemKind } from './kinds';
import { clamp } from '@/lib/math';

export type Range = { date: IsoDate; startMinute: number; durationMinutes: number };
type RangeValues = Pick<FormValues, 'date' | 'startMinute' | 'durationMinutes'>;
export type Part = { startMinute: number; endMinute: number };

/** From the press at `anchor` to the minute `to` of the same day; the quarter hour pressed in is always inside. */
export function selectedRange(anchor: Spot, to: number): Range {
    const cell = Math.floor(clamp(anchor.minute, 0, MINUTES_PER_DAY - STEP) / STEP) * STEP;
    const edge = clamp(snap(to), 0, MINUTES_PER_DAY);
    const up = to < anchor.minute;
    const startMinute = up ? Math.min(edge, cell) : cell;
    const end = up ? cell + STEP : Math.max(edge, cell + STEP);
    return { date: anchor.date, startMinute, durationMinutes: end - startMinute };
}

/** What the panel holds as a range; none without a time. A task stops at midnight, an event runs on (BR-TSK-05). */
export function rangeOf(kind: ItemKind, { date, startMinute, durationMinutes }: RangeValues): Range | null {
    if (startMinute === null) return null;
    const most = kind === 'task' ? MINUTES_PER_DAY - startMinute : Infinity;
    return { date, startMinute, durationMinutes: Math.min(durationMinutes, most) };
}

/** While the date is half typed, the range stays on the day it was last drawn on. */
export function heldRange(was: Range | null, now: Range | null): Range | null {
    return now?.date === '' && was !== null ? { ...now, date: was.date } : now;
}

export function partOn({ date: first, startMinute, durationMinutes }: Range, date: IsoDate): Part | null {
    const end = startMinute + durationMinutes;
    if (date === first) return { startMinute, endMinute: Math.min(end, MINUTES_PER_DAY) };
    // Back from the day asked about: the panel's date may still be half typed.
    if (end <= MINUTES_PER_DAY || addDays(date, -1) !== first) return null;
    return { startMinute: 0, endMinute: Math.min(end - MINUTES_PER_DAY, MINUTES_PER_DAY) };
}
