// Sample data for the landing page's picture and demo. It is a made-up week, never anyone's real data.

export type Tint = 'grey' | 'brown' | 'orange' | 'green' | 'blue' | 'purple' | 'pink';

export const TINT_CLASS: Record<Tint, string> = {
    grey: 'bg-tint-grey',
    brown: 'bg-tint-brown',
    orange: 'bg-tint-orange',
    green: 'bg-tint-green',
    blue: 'bg-tint-blue',
    purple: 'bg-tint-purple',
    pink: 'bg-tint-pink',
};

/** The sample week: Monday 28 December to Sunday 3 January. Today is Tuesday the 29th. */
export const WEEK = [
    { name: 'Mon', num: 28 },
    { name: 'Tue', num: 29 },
    { name: 'Wed', num: 30 },
    { name: 'Thu', num: 31 },
    { name: 'Fri', num: 1 },
    { name: 'Sat', num: 2 },
    { name: 'Sun', num: 3 },
] as const;

export const TODAY_INDEX = 1;
export const WEEK_RANGE = '28 Dec – 3 Jan 2027';

export type SampleItem = {
    day: number;
    title: string;
    startMinute: number;
    endMinute: number;
    kind: 'event' | 'task' | 'suggestion';
    tint: Tint;
};

const at = (hour: number, minute = 0) => hour * 60 + minute;

export const SAMPLE_ITEMS: readonly SampleItem[] = [
    { day: 0, title: 'Standup', startMinute: at(9, 30), endMinute: at(10), kind: 'event', tint: 'grey' },
    { day: 0, title: 'Year-end note', startMinute: at(10, 30), endMinute: at(12), kind: 'event', tint: 'blue' },
    { day: 0, title: 'Lunch with Maya', startMinute: at(12, 30), endMinute: at(13, 30), kind: 'event', tint: 'green' },
    { day: 0, title: 'Gym', startMinute: at(16), endMinute: at(17), kind: 'event', tint: 'pink' },
    { day: 1, title: 'Standup', startMinute: at(9, 30), endMinute: at(10), kind: 'event', tint: 'grey' },
    { day: 1, title: 'Focus: Q1 plan', startMinute: at(10), endMinute: at(12), kind: 'suggestion', tint: 'grey' },
    { day: 1, title: 'Dentist', startMinute: at(14), endMinute: at(15), kind: 'event', tint: 'purple' },
    { day: 1, title: 'Pay invoices', startMinute: at(16), endMinute: at(16, 30), kind: 'task', tint: 'grey' },
    { day: 2, title: 'Standup', startMinute: at(9, 30), endMinute: at(10), kind: 'event', tint: 'grey' },
    { day: 2, title: 'Design review', startMinute: at(11), endMinute: at(12), kind: 'event', tint: 'purple' },
    { day: 2, title: 'Pick up parcel', startMinute: at(13), endMinute: at(13, 30), kind: 'task', tint: 'grey' },
    { day: 2, title: 'Plan the trip', startMinute: at(14, 30), endMinute: at(16), kind: 'event', tint: 'orange' },
    { day: 3, title: 'Team lunch', startMinute: at(12), endMinute: at(13, 30), kind: 'event', tint: 'brown' },
    { day: 3, title: 'Reading', startMinute: at(15), endMinute: at(16), kind: 'event', tint: 'blue' },
    { day: 4, title: 'Long walk', startMinute: at(10), endMinute: at(12), kind: 'event', tint: 'green' },
    { day: 5, title: 'Brunch', startMinute: at(10, 30), endMinute: at(12), kind: 'event', tint: 'pink' },
    { day: 5, title: 'Groceries', startMinute: at(14), endMinute: at(14, 30), kind: 'task', tint: 'grey' },
    { day: 6, title: 'Weekly review', startMinute: at(16), endMinute: at(17), kind: 'event', tint: 'blue' },
];

/** 24-hour clock, as the app shows it. */
export function clock(minute: number): string {
    const h = Math.floor(minute / 60);
    const m = minute % 60;
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
}

export function range(item: Pick<SampleItem, 'startMinute' | 'endMinute'>): string {
    return `${clock(item.startMinute)}–${clock(item.endMinute)}`;
}
