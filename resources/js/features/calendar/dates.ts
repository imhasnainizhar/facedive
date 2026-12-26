// Calendar dates as plain "YYYY-MM-DD" text. All arithmetic is on civil days (no zone, no daylight saving), so it
// cannot drift with the browser's zone.

export type IsoDate = string;

const DAYS_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const;
const MONTH_NAMES = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const;
const MONTH_LONG = [
    'January',
    'February',
    'March',
    'April',
    'May',
    'June',
    'July',
    'August',
    'September',
    'October',
    'November',
    'December',
] as const;

export const MINUTES_PER_DAY = 1440;

export type Civil = { year: number; month: number; day: number };

const PATTERN = /^(\d{4})-(\d{2})-(\d{2})$/;

export function parseDate(value: string): Civil | null {
    const match = PATTERN.exec(value);
    if (match === null) return null;
    const civil = { year: Number(match[1]), month: Number(match[2]), day: Number(match[3]) };
    return formatDate(fromDayNumber(toDayNumber(civil))) === value ? civil : null;
}

export function formatDate({ year, month, day }: Civil): IsoDate {
    return `${String(year).padStart(4, '0')}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

/** Days since 1970-01-01 of a civil date. */
export function toDayNumber({ year, month, day }: Civil): number {
    return Math.floor(Date.UTC(year, month - 1, day) / 86_400_000);
}

export function fromDayNumber(days: number): Civil {
    const date = new Date(days * 86_400_000);
    return { year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, day: date.getUTCDate() };
}

function dayNumberOf(date: IsoDate): number {
    const civil = parseDate(date);
    if (civil === null) throw new RangeError(`Not a date: ${date}`);
    return toDayNumber(civil);
}

export function addDays(date: IsoDate, days: number): IsoDate {
    return formatDate(fromDayNumber(dayNumberOf(date) + days));
}

export function diffDays(from: IsoDate, to: IsoDate): number {
    return dayNumberOf(to) - dayNumberOf(from);
}

/** 0 for Monday to 6 for Sunday. */
export function weekdayIndex(date: IsoDate): number {
    return (((dayNumberOf(date) + 3) % 7) + 7) % 7;
}

export function weekStartOf(date: IsoDate): IsoDate {
    return addDays(date, -weekdayIndex(date));
}

export function weekDays(weekStart: IsoDate): IsoDate[] {
    return Array.from({ length: 7 }, (_, index) => addDays(weekStart, index));
}

export function dayOfMonth(date: IsoDate): number {
    return fromDayNumber(dayNumberOf(date)).day;
}

export function weekdayName(date: IsoDate): string {
    return DAYS_NAMES[weekdayIndex(date)] ?? '';
}

/** "Mon 28 Dec" */
export function shortDate(date: IsoDate): string {
    const { day, month } = fromDayNumber(dayNumberOf(date));
    return `${weekdayName(date)} ${day} ${MONTH_NAMES[month - 1] ?? ''}`;
}

/** "28 Dec – 3 Jan" or "28 – 31 Dec" */
export function weekRangeLabel(weekStart: IsoDate): string {
    const first = fromDayNumber(dayNumberOf(weekStart));
    const last = fromDayNumber(dayNumberOf(weekStart) + 6);
    const lastMonth = MONTH_NAMES[last.month - 1] ?? '';
    if (first.month === last.month) return `${first.day} – ${last.day} ${lastMonth}`;
    return `${first.day} ${MONTH_NAMES[first.month - 1] ?? ''} – ${last.day} ${lastMonth}`;
}

export function monthTitle(date: IsoDate): string {
    const { year, month } = fromDayNumber(dayNumberOf(date));
    return `${MONTH_LONG[month - 1] ?? ''} ${year}`;
}

/** 90 -> "01:30" */
export function clock(minute: number): string {
    const safe = Math.max(0, Math.min(MINUTES_PER_DAY, minute));
    return `${String(Math.floor(safe / 60)).padStart(2, '0')}:${String(safe % 60).padStart(2, '0')}`;
}

/** 90 -> "1 h 30 min" */
export function durationLabel(minutes: number): string {
    if (minutes < 60) return `${minutes} min`;
    const hours = Math.floor(minutes / 60);
    const rest = minutes % 60;
    return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
}
