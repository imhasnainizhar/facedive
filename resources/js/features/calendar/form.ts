// What the panel edits, how it is checked, and what it becomes when sent. Pure, so it can be tested without a page.

import { MINUTES_PER_DAY, parseDate } from './dates';
import type { EventFields, TaskFields } from './api';
import { DEFAULT_TASK_MINUTES } from './placement';
import { instantAt, isoOfInstant, wallAt } from './zone';
import type { Event, Tag, Task } from '@/types';

export const TITLE_MAX = 200;
export const MIN_TASK_MINUTES = 5;
export const MAX_TASK_MINUTES = 1440;

export type FormValues = {
    title: string;
    /** "" when the item has no day. */
    date: string;
    startMinute: number | null;
    durationMinutes: number;
    tag: Tag | null;
    status: Task['status'];
};

export type FormErrors = Partial<Record<'title' | 'date' | 'time' | 'duration', string>>;

export const EMPTY_VALUES: FormValues = {
    title: '',
    date: '',
    startMinute: null,
    durationMinutes: DEFAULT_TASK_MINUTES,
    tag: null,
    status: 'todo',
};

export function valuesOfTask(task: Task): FormValues {
    return {
        title: task.title,
        date: task.dueOn ?? '',
        startMinute: task.startMinute,
        durationMinutes: task.durationMinutes ?? DEFAULT_TASK_MINUTES,
        tag: task.tag,
        status: task.status,
    };
}

export function valuesOfEvent(event: Event, timeZone: string): FormValues {
    const starts = Date.parse(event.startsAt);
    const minutes = Math.max(MIN_TASK_MINUTES, Math.round((Date.parse(event.endsAt) - starts) / 60_000));
    const wall = wallAt(starts, timeZone);
    return { ...EMPTY_VALUES, title: event.title, date: wall.date, startMinute: wall.minute, durationMinutes: minutes };
}

function titleError(title: string): string | null {
    const length = title.trim().length;
    if (length === 0) return 'Give it a title.';
    if (length > TITLE_MAX) return `Keep the title under ${TITLE_MAX + 1} characters.`;
    return null;
}

export function taskErrors(values: FormValues): FormErrors {
    const errors: FormErrors = {};
    const title = titleError(values.title);
    if (title !== null) errors.title = title;
    if (values.date !== '' && parseDate(values.date) === null) errors.date = 'Pick a real date.';
    if (values.startMinute !== null && values.date === '') errors.time = 'Pick a day before a time.';
    if (values.startMinute !== null && values.date !== '') {
        if (values.durationMinutes < MIN_TASK_MINUTES || values.durationMinutes > MAX_TASK_MINUTES) {
            errors.duration = 'A task lasts from 5 minutes to 24 hours.';
        } else if (values.startMinute + values.durationMinutes > MINUTES_PER_DAY) {
            errors.duration = 'A task has to end by midnight.';
        }
    }
    return errors;
}

export function eventErrors(values: FormValues): FormErrors {
    const errors: FormErrors = {};
    const title = titleError(values.title);
    if (title !== null) errors.title = title;
    if (parseDate(values.date) === null) errors.date = 'Pick a day.';
    if (values.startMinute === null) errors.time = 'Pick a start time.';
    if (values.durationMinutes < MIN_TASK_MINUTES) errors.duration = 'An event lasts at least 5 minutes.';
    return errors;
}

export function taskFieldsOf(values: FormValues): TaskFields {
    const timed = values.date !== '' && values.startMinute !== null;
    return {
        title: values.title.trim(),
        dueOn: values.date === '' ? null : values.date,
        startMinute: timed ? values.startMinute : null,
        durationMinutes: timed ? values.durationMinutes : null,
        tag: values.tag,
    };
}

/** The moments the event starts and ends: the wall time in the person's zone, then the real length after it. */
export function eventFieldsOf(values: FormValues, timeZone: string): EventFields {
    const start = instantAt({ date: values.date, minute: values.startMinute ?? 0 }, timeZone);
    return {
        title: values.title.trim(),
        startsAt: isoOfInstant(start),
        endsAt: isoOfInstant(start + values.durationMinutes * 60_000),
    };
}

/** One id per form, made once, so a second click or a retry names the same request (BH-TSK-17). */
export function newKey(): string {
    if (typeof crypto.randomUUID === 'function') return crypto.randomUUID();
    const bytes = crypto.getRandomValues(new Uint8Array(16));
    bytes[6] = ((bytes[6] ?? 0) & 0x0f) | 0x40;
    bytes[8] = ((bytes[8] ?? 0) & 0x3f) | 0x80;
    const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
