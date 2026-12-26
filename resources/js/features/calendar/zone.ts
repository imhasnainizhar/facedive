// Events are real moments; the person sees them in their own time zone. Everything here goes through Intl with the
// person's zone name, never the browser's zone, and works per moment so a week with a clock change stays right.

import { formatDate, MINUTES_PER_DAY, parseDate, toDayNumber } from './dates';
import type { IsoDate } from './dates';

export type Wall = { date: IsoDate; minute: number };

const DAY_MS = MINUTES_PER_DAY * 60_000;

const formatters = new Map<string, Intl.DateTimeFormat>();

function formatterFor(timeZone: string): Intl.DateTimeFormat {
    let formatter = formatters.get(timeZone);
    if (formatter === undefined) {
        formatter = new Intl.DateTimeFormat('en-US', {
            timeZone,
            hourCycle: 'h23',
            year: 'numeric',
            month: '2-digit',
            day: '2-digit',
            hour: '2-digit',
            minute: '2-digit',
            second: '2-digit',
        });
        formatters.set(timeZone, formatter);
    }
    return formatter;
}

function partsOf(ms: number, timeZone: string): Record<string, number> {
    const parts: Record<string, number> = {};
    for (const part of formatterFor(timeZone).formatToParts(new Date(ms))) {
        if (part.type !== 'literal') parts[part.type] = Number(part.value);
    }
    return parts;
}

/** The clock on the wall in `timeZone` at the moment `ms`. */
export function wallAt(ms: number, timeZone: string): Wall {
    const parts = partsOf(ms, timeZone);
    const date = formatDate({ year: parts.year ?? 1970, month: parts.month ?? 1, day: parts.day ?? 1 });
    return { date, minute: (parts.hour ?? 0) * 60 + (parts.minute ?? 0) };
}

/** Minutes the zone is ahead of UTC at the moment `ms`. */
function offsetMinutes(ms: number, timeZone: string): number {
    const parts = partsOf(ms, timeZone);
    const asUtc = Date.UTC(
        parts.year ?? 1970,
        (parts.month ?? 1) - 1,
        parts.day ?? 1,
        parts.hour ?? 0,
        parts.minute ?? 0,
        parts.second ?? 0,
    );
    return Math.round((asUtc - Math.floor(ms / 1000) * 1000) / 60_000);
}

/**
 * The moment the wall in `timeZone` shows `minute` on `date`. A time skipped by a clock change moves forward by what
 * was skipped; a time shown twice is the first of the two.
 */
export function instantAt({ date, minute }: Wall, timeZone: string): number {
    const asUtc = wallLine({ date, minute }) * 60_000;
    const before = asUtc - offsetMinutes(asUtc - DAY_MS, timeZone) * 60_000;
    const after = asUtc - offsetMinutes(asUtc + DAY_MS, timeZone) * 60_000;
    const shown = [before, after].filter((ms) => wallLine(wallAt(ms, timeZone)) * 60_000 === asUtc);
    return shown.length > 0 ? Math.min(...shown) : Math.max(before, after);
}

export function isoOfInstant(ms: number): string {
    return new Date(ms).toISOString();
}

export function isValidTimeZone(timeZone: string): boolean {
    try {
        formatterFor(timeZone);
        return true;
    } catch {
        return false;
    }
}

/** A position on a shared line of minutes: whole days since 1970 times a day, plus the minute. */
export function wallLine({ date, minute }: Wall): number {
    const civil = parseDate(date);
    if (civil === null) throw new RangeError(`Not a date: ${date}`);
    return toDayNumber(civil) * MINUTES_PER_DAY + minute;
}
