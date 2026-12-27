// When something happened, in the words of a list of connected apps.

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const DATE = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' });
const DATE_WITH_YEAR = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

/** "5 minutes ago" for the last days, then the date. `now` is a parameter so the words can be tested. */
export function ago(iso: string, now: number): string {
    const then = Date.parse(iso);
    const passed = now - then;
    if (Number.isNaN(then)) return '';
    if (passed < MINUTE) return 'just now';
    if (passed < HOUR) return plural(Math.floor(passed / MINUTE), 'minute');
    if (passed < DAY) return plural(Math.floor(passed / HOUR), 'hour');
    if (passed < 7 * DAY) return plural(Math.floor(passed / DAY), 'day');
    const date = new Date(then);
    return (date.getFullYear() === new Date(now).getFullYear() ? DATE : DATE_WITH_YEAR).format(date);
}

function plural(count: number, unit: string): string {
    return `${count} ${unit}${count === 1 ? '' : 's'} ago`;
}
