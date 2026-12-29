// BH-CAL-11 to 15 (rules/tasks-and-calendar.md).

import { addDays, clock, DEFAULT_TASK_MINUTES, MINUTES_PER_DAY, shortDate } from './dates';
import type { IsoDate } from './dates';
import { changed } from './form';
import type { ItemKind, ItemOf, ItemRef } from './kinds';
import { instantAt, isoOfInstant, wallAt, wallLine } from './zone';
import { clamp } from '@/lib/math';
import type { Event, Task } from '@/types';

export const STEP = 15;

export type Subject = { kind: 'task'; item: Task } | { kind: 'event'; item: Event };
export type Find = <K extends ItemKind>(kind: K, id: string) => ItemOf[K] | undefined;

export type Spot = { date: IsoDate; minute: number };
export type Area = 'row' | 'hours';
export type Grab = { subject: Subject; mode: 'move' | 'resize'; from: Area; at: Spot };
export type Target = Spot & { over: Area };
/** An item before and after a drop. */
export type Drop = { kind: 'task'; was: Task; now: Task } | { kind: 'event'; was: Event; now: Event };

export function subjectOf({ kind, id }: ItemRef, find: Find): Subject | null {
    if (kind === 'task') {
        const item = find(kind, id);
        return item === undefined ? null : { kind, item };
    }
    if (kind === 'event') {
        const item = find(kind, id);
        return item === undefined ? null : { kind, item };
    }
    return null;
}

export function canMove(subject: Subject): boolean {
    return subject.kind === 'task' ? subject.item.status !== 'done' : subject.item.editable;
}

/** Ending at midnight is the end of the day before, not the start of the next. */
const lastDayOf = (event: Event, timeZone: string) => wallAt(Date.parse(event.endsAt) - 60_000, timeZone).date;

/** Only the last part of an event has its end. */
export function canResize(subject: Subject, date: IsoDate, timeZone: string): boolean {
    if (!canMove(subject)) return false;
    if (subject.kind === 'task') return subject.item.startMinute !== null;
    return !subject.item.allDay && lastDayOf(subject.item, timeZone) === date;
}

export const snap = (minutes: number) => Math.round(minutes / STEP) * STEP;
const dayLine = (date: IsoDate) => wallLine({ date, minute: 0 });
/** Under half a step up or down, so that a drag to another day keeps a time such as 10:05. */
const level = (delta: number) => Math.abs(delta) < STEP / 2;
const shifted = (start: number, delta: number) => (level(delta) ? start : snap(start + delta));
const stretched = (length: number, delta: number, max: number) =>
    level(delta) ? length : Math.min(max, Math.max(STEP, snap(length + delta)));

function droppedTask({ mode, at }: Grab, task: Task, to: Target): Task {
    const delta = to.minute - at.minute;
    const length = task.durationMinutes ?? DEFAULT_TASK_MINUTES;
    if (mode === 'resize') {
        const next = stretched(length, delta, MINUTES_PER_DAY - (task.startMinute ?? 0));
        return next === length ? task : { ...task, durationMinutes: next };
    }
    // The last quarter hour from which it still ends by midnight (BR-TSK-05).
    const latest = Math.floor((MINUTES_PER_DAY - length) / STEP) * STEP;
    // Below 0 only for a task longer than a day, which then ends at midnight.
    const earliest = Math.min(0, latest);
    const dueOn = to.date;
    if (task.startMinute === null) {
        if (to.over === 'row') return { ...task, dueOn };
        const startMinute = clamp(Math.floor(to.minute / STEP) * STEP, earliest, latest);
        return { ...task, dueOn, startMinute, durationMinutes: length };
    }
    const start = shifted(task.startMinute, delta);
    return { ...task, dueOn, startMinute: start === task.startMinute ? start : clamp(start, earliest, latest) };
}

function droppedEvent({ mode, from, at }: Grab, event: Event, to: Target, timeZone: string): Event {
    const starts = Date.parse(event.startsAt);
    const ends = Date.parse(event.endsAt);
    const delta = to.minute - at.minute;
    const was = wallAt(starts, timeZone);
    const line = dayLine(was.date) + was.minute;
    const instantOf = (wall: number) => {
        const date = addDays(was.date, Math.floor((wall - dayLine(was.date)) / MINUTES_PER_DAY));
        return instantAt({ date, minute: wall - dayLine(date) }, timeZone);
    };
    if (mode === 'resize') {
        // By the clock, so the end lands where the pointer is on a day the clocks change too.
        const until = wallLine(wallAt(ends, timeZone));
        const length = until - line;
        const next = stretched(length, delta, Infinity);
        if (next === length) return event;
        // `instantOf` takes the first of a time shown twice; an end that is the second stays with the second.
        const later = ends - instantOf(until);
        const first = instantOf(line + next);
        const end = wallLine(wallAt(first + later, timeZone)) === line + next ? first + later : first;
        return { ...event, endsAt: isoOfInstant(Math.max(starts + STEP * 60_000, end)) };
    }

    const days = (dayLine(to.date) - dayLine(at.date)) / MINUTES_PER_DAY;
    const real = ends - starts;
    const startingAt = (ms: number, endsAt = ms + real): Event => ({
        ...event,
        startsAt: isoOfInstant(ms),
        endsAt: isoOfInstant(endsAt),
    });
    if (from === 'row') {
        if (days === 0) return event;
        const later = (ms: number) => {
            const wall = wallAt(ms, timeZone);
            return instantAt({ date: addDays(wall.date, days), minute: wall.minute }, timeZone);
        };
        // An all-day event covers whole days, whatever their length; a timed one keeps its real length.
        return event.allDay ? startingAt(later(starts), later(ends)) : startingAt(later(starts));
    }

    const sameTime = line + days * MINUTES_PER_DAY;
    let next = shifted(sameTime, delta);
    // Taken by its first part it starts on the day it is dropped on; a later part may take the start to the day before.
    if (next !== sameTime && at.date === was.date) {
        next = clamp(next, dayLine(to.date), dayLine(to.date) + MINUTES_PER_DAY - STEP);
    }
    return next === line ? event : startingAt(instantOf(next));
}

export function dropped(grab: Grab, to: Target, timeZone: string): Subject {
    const { subject, mode, from, at } = grab;
    // Over the day heads an item taken from the hours is given a day, never another time.
    const spot = mode === 'move' && from === 'hours' && to.over === 'row' ? { ...to, minute: at.minute } : to;
    return subject.kind === 'task'
        ? { kind: 'task', item: droppedTask(grab, subject.item, spot) }
        : { kind: 'event', item: droppedEvent(grab, subject.item, spot, timeZone) };
}

export const isSame = (a: Subject, b: Subject) => Object.keys(changed<object>(a.item, b.item)).length === 0;

/** When the item is, with events as instants: the server may write the same moment in another way. */
function timesOf({ kind, item }: Subject): Record<string, unknown> {
    return kind === 'task'
        ? { dueOn: item.dueOn, startMinute: item.startMinute, durationMinutes: item.durationMinutes }
        : { startsAt: Date.parse(item.startsAt), endsAt: Date.parse(item.endsAt), allDay: item.allDay };
}

export const subjectIn = (drop: Drop, when: 'was' | 'now'): Subject =>
    drop.kind === 'task' ? { kind: drop.kind, item: drop[when] } : { kind: drop.kind, item: drop[when] };

/** Whether the item still has every time the drop set, so that its Undo takes back the drop and nothing later. */
export function holds(current: Subject, drop: Drop): boolean {
    const set = changed(timesOf(subjectIn(drop, 'was')), timesOf(subjectIn(drop, 'now')));
    const is = timesOf(current);
    return Object.entries(set).every(([field, value]) => is[field] === value);
}

/**
 * The drag of `was` into `shown`, laid on the item as it is now; 'retimed' when it has been given another time
 * meanwhile, and null when it is gone or may no longer move.
 */
export function rebased(was: Subject, shown: Subject, current: Subject | null): Drop | 'retimed' | null {
    if (current === null || !canMove(current)) return null;
    if (Object.keys(changed(timesOf(was), timesOf(current))).length > 0) return 'retimed';
    const set = changed<object>(was.item, shown.item);
    return current.kind === 'task'
        ? { kind: 'task', was: current.item, now: { ...current.item, ...set } }
        : { kind: 'event', was: current.item, now: { ...current.item, ...set } };
}

export function whenOf({ kind, item }: Subject, timeZone: string): string {
    if (kind === 'task') {
        const day = shortDate(item.dueOn ?? '');
        if (item.startMinute === null) return day;
        const end = item.startMinute + (item.durationMinutes ?? DEFAULT_TASK_MINUTES);
        return `${day}, ${clock(item.startMinute)}–${clock(end)}`;
    }
    const start = wallAt(Date.parse(item.startsAt), timeZone);
    const endsAt = Date.parse(item.endsAt);
    const last = lastDayOf(item, timeZone);
    const end = wallLine(wallAt(endsAt, timeZone)) - dayLine(last);
    const first = shortDate(start.date);
    if (item.allDay) return start.date === last ? first : `${first} – ${shortDate(last)}`;
    if (start.date === last) return `${first}, ${clock(start.minute)}–${clock(end)}`;
    return `${first}, ${clock(start.minute)} – ${shortDate(last)}, ${clock(end)}`;
}
