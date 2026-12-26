// Sample data for the landing page's picture and demo. It is a made-up week, never anyone's real data.
import { TAG_TINT } from '@/features/calendar/tints';
import { clock, dayOfMonth, weekdayName, weekDays, weekRangeLabel } from '@/features/calendar/dates';
import type { Tag } from '@/types';

const WEEK_START = '2026-12-28';
const MONTH = new Intl.DateTimeFormat('en-GB', { month: 'short', timeZone: 'UTC' });

/** The sample week, Monday to Sunday. */
export const WEEK = weekDays(WEEK_START).map((date) => ({
    name: weekdayName(date),
    num: dayOfMonth(date),
    label: `${weekdayName(date)} ${dayOfMonth(date)} ${MONTH.format(new Date(`${date}T00:00:00Z`))}`,
}));

/** Today in the sample is Tuesday. */
export const TODAY_INDEX = 1;
export const WEEK_RANGE = weekRangeLabel(WEEK_START);

export type SampleItem = {
    day: number;
    title: string;
    startMinute: number;
    endMinute: number;
    kind: 'event' | 'task';
    tag: Tag | null;
};

/** The block colour of a sample item: its tag's tint, grey without one. */
export const tintOf = (item: Pick<SampleItem, 'tag'>): string =>
    item.tag === null ? 'bg-tint-grey' : TAG_TINT[item.tag];

const at = (hour: number, minute = 0) => hour * 60 + minute;

export const SAMPLE_ITEMS: readonly SampleItem[] = [
    { day: 0, title: 'Standup', startMinute: at(9, 30), endMinute: at(10), kind: 'event', tag: null },
    { day: 0, title: 'Year-end note', startMinute: at(10, 30), endMinute: at(12), kind: 'event', tag: 'work' },
    {
        day: 0,
        title: 'Lunch with Maya',
        startMinute: at(12, 30),
        endMinute: at(13, 30),
        kind: 'event',
        tag: 'personal',
    },
    { day: 0, title: 'Gym', startMinute: at(16), endMinute: at(17), kind: 'event', tag: 'health' },
    { day: 1, title: 'Standup', startMinute: at(9, 30), endMinute: at(10), kind: 'event', tag: null },
    { day: 1, title: 'Dentist', startMinute: at(14), endMinute: at(15), kind: 'event', tag: 'health' },
    { day: 1, title: 'Pay invoices', startMinute: at(16), endMinute: at(17), kind: 'task', tag: 'admin' },
    { day: 2, title: 'Standup', startMinute: at(9, 30), endMinute: at(10), kind: 'event', tag: null },
    { day: 2, title: 'Design review', startMinute: at(11), endMinute: at(12), kind: 'event', tag: 'work' },
    { day: 2, title: 'Pick up parcel', startMinute: at(13), endMinute: at(14), kind: 'task', tag: null },
    { day: 2, title: 'Plan the trip', startMinute: at(14, 30), endMinute: at(16), kind: 'event', tag: 'personal' },
    { day: 3, title: 'Team lunch', startMinute: at(12), endMinute: at(13, 30), kind: 'event', tag: 'personal' },
    { day: 3, title: 'Reading', startMinute: at(15), endMinute: at(16), kind: 'event', tag: 'work' },
    { day: 4, title: 'Long walk', startMinute: at(10), endMinute: at(12), kind: 'event', tag: 'personal' },
    { day: 5, title: 'Brunch', startMinute: at(10, 30), endMinute: at(12), kind: 'event', tag: 'personal' },
    { day: 5, title: 'Groceries', startMinute: at(14), endMinute: at(15), kind: 'task', tag: 'admin' },
    { day: 6, title: 'Weekly review', startMinute: at(16), endMinute: at(17), kind: 'event', tag: 'work' },
];

export function range(item: Pick<SampleItem, 'startMinute' | 'endMinute'>): string {
    return `${clock(item.startMinute)}–${clock(item.endMinute)}`;
}
