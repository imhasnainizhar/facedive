// What the panel edits, how it is checked, and what it becomes when sent. Pure, so it can be tested without a page.

import type { EventFields, FieldsOf, PatchOf, TaskFields } from './api';
import {
    addDays,
    DEFAULT_START_MINUTE,
    DEFAULT_TASK_MINUTES,
    FIRST_YEAR,
    LAST_YEAR,
    MINUTES_PER_DAY,
    parseDate,
    toDayNumber,
} from './dates';
import type { IsoDate } from './dates';
import type { ItemKind, ItemOf } from './kinds';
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
    /** How many days an all-day event covers; absent for everything else. */
    days?: number;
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

/** A date box holds "" while a date is half typed, so typing never takes the time away; only Clear does. */
export const typedDate = (date: string): Partial<FormValues> => ({ date });

export const CLEARED_DATE: Partial<FormValues> = { date: '', startMinute: null };

function valuesOfTask(task: Task): FormValues {
    return {
        title: task.title,
        date: task.dueOn ?? '',
        startMinute: task.startMinute,
        durationMinutes: task.durationMinutes ?? DEFAULT_TASK_MINUTES,
        tag: task.tag,
        status: task.status,
    };
}

function valuesOfEvent(event: Event, timeZone: string): FormValues {
    const starts = Date.parse(event.startsAt);
    const minutes = Math.max(MIN_TASK_MINUTES, Math.round((Date.parse(event.endsAt) - starts) / 60_000));
    const wall = wallAt(starts, timeZone);
    if (event.allDay) {
        // By calendar days: a day a clock change falls on is not 24 hours long.
        const last = wallAt(Date.parse(event.endsAt), timeZone).date;
        const days = Math.max(1, daysBetween(wall.date, last));
        return { ...EMPTY_VALUES, title: event.title, date: wall.date, startMinute: 0, days };
    }
    return { ...EMPTY_VALUES, title: event.title, date: wall.date, startMinute: wall.minute, durationMinutes: minutes };
}

function daysBetween(first: IsoDate, last: IsoDate): number {
    const from = parseDate(first);
    const to = parseDate(last);
    return from === null || to === null ? 0 : toDayNumber(to) - toDayNumber(from);
}

function titleError(title: string): string | null {
    // Characters, as the server counts them: an emoji is one.
    const length = Array.from(title.trim()).length;
    if (length === 0) return 'Give it a title.';
    if (length > TITLE_MAX) return `Keep the title under ${TITLE_MAX + 1} characters.`;
    return null;
}

function dateError(date: string): string | null {
    const civil = parseDate(date);
    if (civil === null) return 'Pick a real date.';
    if (civil.year < FIRST_YEAR || civil.year > LAST_YEAR) return `Pick a date from ${FIRST_YEAR} to ${LAST_YEAR}.`;
    return null;
}

function taskErrors(values: FormValues): FormErrors {
    const errors: FormErrors = {};
    const title = titleError(values.title);
    if (title !== null) errors.title = title;
    const date = values.date === '' ? null : dateError(values.date);
    if (date !== null) errors.date = date;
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

function eventErrors(values: FormValues): FormErrors {
    const errors: FormErrors = {};
    const title = titleError(values.title);
    if (title !== null) errors.title = title;
    const date = values.date === '' ? 'Pick a day.' : dateError(values.date);
    if (date !== null) errors.date = date;
    if (values.startMinute === null) errors.time = 'Pick a start time.';
    if (values.durationMinutes < MIN_TASK_MINUTES) errors.duration = 'An event lasts at least 5 minutes.';
    return errors;
}

function taskFieldsOf(values: FormValues): TaskFields {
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
function eventFieldsOf(values: FormValues, timeZone: string): EventFields {
    if (values.days !== undefined) {
        const midnight = (date: IsoDate) => isoOfInstant(instantAt({ date, minute: 0 }, timeZone));
        return {
            title: values.title.trim(),
            startsAt: midnight(values.date),
            endsAt: midnight(addDays(values.date, values.days)),
        };
    }
    const start = instantAt({ date: values.date, minute: values.startMinute ?? 0 }, timeZone);
    return {
        title: values.title.trim(),
        startsAt: isoOfInstant(start),
        endsAt: isoOfInstant(start + values.durationMinutes * 60_000),
    };
}

/** The fields of `now` that differ from `was`. */
export function changed<T extends object>(was: T, now: T): Partial<T> {
    const patch: Partial<T> = {};
    for (const key in now) if (now[key] !== was[key]) patch[key] = now[key];
    return patch;
}

/**
 * What `event` held for each field of `patch`: the server refuses to save over a later change in Google. A change of
 * either end carries both, so our length never lands on a start that Google moved.
 */
export function seenOf(event: Event, patch: object): Partial<EventFields> {
    return {
        ...('title' in patch ? { title: event.title } : {}),
        ...('startsAt' in patch || 'endsAt' in patch ? { startsAt: event.startsAt, endsAt: event.endsAt } : {}),
    };
}

/** What stays typed once Google's version of an event is shown: the fields Google had not changed. */
export function editsKept(seen: Event, theirs: Event, edits: Partial<FormValues>): Partial<FormValues> {
    const same = (a: string, b: string) => Date.parse(a) === Date.parse(b);
    const kept = { ...edits };
    if (theirs.title !== seen.title) delete kept.title;
    if (!same(theirs.startsAt, seen.startsAt) || !same(theirs.endsAt, seen.endsAt)) {
        delete kept.date;
        delete kept.startMinute;
        delete kept.durationMinutes;
    }
    return kept;
}

/** What one kind does with the panel's values. */
export type KindForm<K extends ItemKind> = {
    valuesOf: (item: ItemOf[K], timeZone: string) => FormValues;
    /** What has to be filled in when the panel turns to this kind. */
    filledIn: (values: FormValues, today: IsoDate) => Partial<FormValues>;
    errors: (values: FormValues) => FormErrors;
    fields: (values: FormValues, timeZone: string) => FieldsOf[K];
    /** Only what the person changed, so a save never undoes a change made elsewhere. */
    patch: (item: ItemOf[K], values: FormValues, timeZone: string) => PatchOf[K];
    /** What a stored item still lacks of what was sent. */
    missing: (item: ItemOf[K], sent: FieldsOf[K]) => PatchOf[K];
    /** How a new item looks before the server answers. */
    drawn: (id: string, fields: FieldsOf[K]) => ItemOf[K];
    /** How a change looks before the server answers. */
    drawnPatch: (patch: PatchOf[K]) => Partial<ItemOf[K]>;
};

export const taskForm: KindForm<'task'> = {
    valuesOf: valuesOfTask,
    filledIn: () => ({}),
    errors: taskErrors,
    fields: taskFieldsOf,
    patch: (task, values) => ({
        ...changed(taskFieldsOf(valuesOfTask(task)), taskFieldsOf(values)),
        ...(values.status === task.status ? {} : { status: values.status }),
    }),
    missing: ({ title, dueOn, startMinute, durationMinutes, tag }, sent) =>
        changed({ title, dueOn, startMinute, durationMinutes, tag }, sent),
    drawn: (id, fields) => ({ id, status: 'todo', doneAt: null, files: [], ...fields }),
    drawnPatch: (patch) =>
        patch.status === undefined
            ? patch
            : { ...patch, doneAt: patch.status === 'done' ? new Date().toISOString() : null },
};

export const eventForm: KindForm<'event'> = {
    valuesOf: valuesOfEvent,
    filledIn: (values, today) => ({
        date: values.date === '' ? today : values.date,
        startMinute: values.startMinute ?? DEFAULT_START_MINUTE,
    }),
    errors: eventErrors,
    fields: eventFieldsOf,
    // The start is left alone unless its date or time changed: a wall time shown twice cannot say which one it was.
    patch: (event, values, timeZone) => {
        const was = valuesOfEvent(event, timeZone);
        const now = eventFieldsOf(values, timeZone);
        const title = now.title === event.title ? {} : { title: now.title };
        if (values.date !== was.date || values.startMinute !== was.startMinute) {
            return { ...title, startsAt: now.startsAt, endsAt: now.endsAt };
        }
        if (values.durationMinutes === was.durationMinutes) return title;
        return { ...title, endsAt: isoOfInstant(Date.parse(event.startsAt) + values.durationMinutes * 60_000) };
    },
    missing: (event, sent) => ({
        ...(event.title === sent.title ? {} : { title: sent.title }),
        ...(Date.parse(event.startsAt) === Date.parse(sent.startsAt) ? {} : { startsAt: sent.startsAt }),
        ...(Date.parse(event.endsAt) === Date.parse(sent.endsAt) ? {} : { endsAt: sent.endsAt }),
    }),
    drawn: (id, fields) => ({
        id,
        source: 'own',
        allDay: false,
        editable: true,
        readOnlyWhy: null,
        link: null,
        ...fields,
    }),
    drawnPatch: (patch) => patch,
};

export type EditTarget<K extends ItemKind = ItemKind> = {
    [P in K]: { mode: 'edit'; kind: P; item: ItemOf[P] };
}[K];

export function editTarget<K extends ItemKind>(kind: K, item: ItemOf[K]): EditTarget<K> {
    return { mode: 'edit', kind, item };
}

export type PanelTarget =
    | { mode: 'create'; kind: ItemKind; seed: { date: string; startMinute: number | null; durationMinutes?: number } }
    | EditTarget;

/** A panel as the person left it: enough to open it again with nothing lost. */
export type Draft = {
    /** Names the create request, so a second click or a retry is the same request (BH-TSK-17). */
    key: string;
    target: PanelTarget;
    kind: ItemKind;
    /** Only what the person changed; everything else follows the item. */
    edits: Partial<FormValues>;
    refusal: string | null;
    /** The server's code for `refusal`. */
    code?: string | null;
};

export function newDraft(target: PanelTarget): Draft {
    return { key: newKey(), target, kind: target.kind, edits: {}, refusal: null };
}

export function newKey(): string {
    if (typeof crypto.randomUUID === 'function') return crypto.randomUUID();
    const bytes = crypto.getRandomValues(new Uint8Array(16));
    bytes[6] = ((bytes[6] ?? 0) & 0x0f) | 0x40;
    bytes[8] = ((bytes[8] ?? 0) & 0x3f) | 0x80;
    const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
