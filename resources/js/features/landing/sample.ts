// Sample data for the landing page's pictures and demo: made-up weeks, never anyone's real data. Each section has its
// own, so the page never shows the same week twice.
import { TAG_TINT } from '@/features/calendar/tints';
import type { IconName } from '@/components/ui/Icon';
import { clock, dayOfMonth, weekdayName, weekDays, weekRangeLabel } from '@/features/calendar/dates';
import type { Tag } from '@/types';

const WEEK_START = '2026-12-28';
const MONTH = new Intl.DateTimeFormat('en-GB', { month: 'short', timeZone: 'UTC' });

/** The sample week, Monday to Sunday. */
export const DATES = weekDays(WEEK_START);
export const WEEK = DATES.map((date) => ({
    name: weekdayName(date),
    num: dayOfMonth(date),
    label: `${weekdayName(date)} ${dayOfMonth(date)} ${MONTH.format(new Date(`${date}T00:00:00Z`))}`,
}));

/** Today in the sample is Tuesday. */
export const TODAY_INDEX = 1;
export const WEEK_RANGE = weekRangeLabel(WEEK_START);

/** The hours a sample week shows unless a scene asks for more. */
export const FIRST_MINUTE = 9 * 60;
export const HOURS = 9;

export type Layer = 'tasks' | 'events' | 'runs';

export type SampleItem = {
    day: number;
    title: string;
    startMinute: number;
    endMinute: number;
    kind: 'event' | 'task' | 'run';
    tag: Tag | null;
    done?: boolean;
};

export const LAYER_OF: Record<SampleItem['kind'], Layer> = { task: 'tasks', event: 'events', run: 'runs' };

/** The block colour of a sample item: its tag's tint, grey without one. */
export const tintOf = (item: Pick<SampleItem, 'tag'>): string =>
    item.tag === null ? 'bg-tint-grey' : TAG_TINT[item.tag];

export function range(item: Pick<SampleItem, 'startMinute' | 'endMinute'>): string {
    return `${clock(item.startMinute)}–${clock(item.endMinute)}`;
}

export const iconOf = (item: Pick<SampleItem, 'kind'>): IconName =>
    item.kind === 'task' ? 'check-square' : 'calendar';

type Kind = SampleItem['kind'];

export function item(day: number, title: string, from: string, to: string, kind: Kind, tag: Tag | null = null) {
    const minutes = (time: string) => Number(time.slice(0, 2)) * 60 + Number(time.slice(3));
    return { day, title, startMinute: minutes(from), endMinute: minutes(to), kind, tag } satisfies SampleItem;
}

export const HERO_ITEMS: readonly SampleItem[] = [
    item(0, 'Standup', '09:30', '10:00', 'event'),
    item(0, 'Year-end note', '10:30', '12:00', 'event', 'work'),
    item(0, 'Lunch with Maya', '12:30', '13:30', 'event', 'personal'),
    { ...item(0, 'Week brief', '14:00', '15:00', 'run'), done: true },
    item(0, 'Gym', '16:00', '17:00', 'event', 'health'),
    item(1, 'Standup', '09:30', '10:00', 'event'),
    item(1, 'Dentist', '14:00', '15:00', 'event', 'health'),
    item(1, 'Pay invoices', '16:00', '17:00', 'task', 'admin'),
    item(2, 'Standup', '09:30', '10:00', 'event'),
    item(2, 'Design review', '11:00', '12:00', 'event', 'work'),
    item(2, 'Pick up parcel', '13:00', '14:00', 'task'),
    item(2, 'Plan the trip', '14:30', '16:00', 'event', 'personal'),
    item(3, 'Check releases', '10:00', '11:00', 'run'),
    item(3, 'Team lunch', '12:00', '13:30', 'event', 'personal'),
    item(3, 'Reading', '15:00', '16:00', 'event', 'work'),
    item(4, 'Long walk', '10:00', '12:00', 'event', 'personal'),
    item(4, 'Inbox summary', '13:00', '14:00', 'run'),
    item(5, 'Brunch', '10:30', '12:00', 'event', 'personal'),
    item(5, 'Groceries', '14:00', '15:00', 'task', 'admin'),
    item(6, 'Weekly review', '16:00', '17:00', 'event', 'work'),
];

export const STORY_ITEMS: readonly SampleItem[] = [
    item(0, 'Crew sync', '09:30', '10:00', 'event'),
    item(0, 'Storyboard', '10:30', '12:30', 'task', 'work'),
    { ...item(0, 'Log takes', '15:00', '16:00', 'run'), done: true },
    item(1, 'Colour pass', '11:00', '13:00', 'task', 'admin'),
    item(1, 'Client call', '14:00', '15:00', 'event', 'work'),
    item(2, 'Edit the trailer', '10:00', '12:30', 'task', 'personal'),
    item(2, 'Shot review', '13:30', '14:30', 'event', 'health'),
    item(2, 'Render draft', '16:00', '17:00', 'run'),
    item(3, 'Shoot day', '09:30', '13:00', 'event', 'personal'),
    item(3, 'Captions', '15:00', '16:00', 'run'),
    item(4, 'Record voiceover', '10:00', '11:30', 'task', 'health'),
    item(4, 'Screening', '15:00', '16:30', 'event', 'work'),
    item(4, 'Back up footage', '17:00', '18:00', 'run'),
    item(5, 'Location scout', '10:30', '12:30', 'event', 'admin'),
    item(6, 'Cut the teaser', '14:00', '15:30', 'task', 'work'),
];

export const TRY_ITEMS: readonly SampleItem[] = [
    item(2, 'Sketch the poster', '09:30', '10:30', 'task', 'work'),
    item(2, 'Type call', '11:00', '12:00', 'event', 'health'),
    item(2, 'Ramen with Kim', '12:30', '13:15', 'event', 'personal'),
    item(2, 'Export icons', '16:00', '16:45', 'task', 'admin'),
];

export const PLAN_ITEMS: readonly SampleItem[] = [
    item(1, 'Morning check-in', '09:00', '09:45', 'event'),
    item(1, 'Dentist', '14:00', '15:00', 'event', 'health'),
    item(1, 'Write the offer', '16:00', '17:00', 'task', 'admin'),
    item(3, 'Client workshop', '10:00', '12:00', 'event', 'work'),
    item(3, 'Lunch with Ana', '12:30', '13:30', 'event', 'personal'),
    item(4, 'Product demo', '11:00', '12:00', 'event', 'work'),
    item(4, 'Send the quote', '13:00', '14:00', 'task', 'admin'),
];

export const CODE_ITEMS: readonly SampleItem[] = [
    item(0, 'Standup', '09:30', '10:00', 'event'),
    item(0, 'Sprint planning', '10:00', '11:30', 'event', 'work'),
    item(0, 'Code review', '11:30', '12:45', 'task', 'personal'),
    item(0, 'Refactor login', '13:30', '16:00', 'task', 'admin'),
    item(0, 'Write tests', '16:30', '18:00', 'task', 'health'),
    item(0, 'Deploy to staging', '18:30', '19:45', 'task', 'work'),
    item(1, 'Standup', '09:30', '10:00', 'event'),
    item(1, 'Pairing', '10:30', '12:00', 'event', 'health'),
    item(1, 'Flaky build', '13:00', '15:30', 'task'),
    item(1, 'API docs', '16:00', '18:00', 'task', 'personal'),
    item(1, 'On-call handover', '18:30', '19:30', 'event', 'work'),
    item(2, 'Standup', '09:30', '10:00', 'event'),
    item(2, 'Architecture talk', '10:30', '12:00', 'event', 'work'),
    item(2, 'Feedback', '13:00', '14:30', 'task', 'personal'),
    item(2, 'Profile queries', '15:00', '17:30', 'task', 'admin'),
    item(2, 'Bump packages', '18:00', '19:30', 'task', 'health'),
    item(3, 'Standup', '09:30', '10:00', 'event'),
    item(3, 'Index migration', '10:30', '12:30', 'task', 'health'),
    item(3, 'Changelog', '13:00', '15:00', 'task', 'admin'),
    item(3, 'Bug triage', '15:30', '17:30', 'event', 'health'),
    item(3, 'Design handoff', '18:00', '19:30', 'event', 'personal'),
    item(4, 'Standup', '09:30', '10:00', 'event'),
    item(4, 'Freeze main', '10:30', '12:00', 'event', 'work'),
    item(4, 'QA pass', '13:00', '14:45', 'task', 'admin'),
    item(4, 'Ship release', '15:00', '17:00', 'task', 'personal'),
    item(4, 'Retro', '17:30', '18:45', 'event', 'health'),
];

/** The still story: each step has a day of its own, so a phone never shows an empty or repeated one. */
export const STILL_DAY: readonly number[] = [0, 1, 3, 4, 2];
export const STILL_ITEMS: readonly SampleItem[] = [
    item(0, 'Crew sync', '09:30', '10:00', 'event'),
    item(0, 'Storyboard', '10:30', '12:30', 'task', 'work'),
    item(0, 'Log takes', '15:00', '16:00', 'run'),
    item(1, 'Colour pass', '10:00', '12:00', 'task', 'admin'),
    item(1, 'Sound mix', '13:00', '14:30', 'task', 'work'),
    item(1, 'Send stills', '15:30', '16:30', 'task', 'personal'),
    item(3, 'Shoot day', '09:30', '13:00', 'event', 'personal'),
    item(3, 'Crew lunch', '13:00', '14:00', 'event'),
    item(3, 'Client call', '15:00', '16:00', 'event', 'work'),
    item(4, 'Transcribe', '09:30', '10:30', 'run'),
    item(4, 'Captions', '12:00', '13:00', 'run'),
    item(4, 'Back up footage', '16:00', '17:00', 'run'),
    item(2, 'Edit the trailer', '10:00', '12:30', 'task', 'personal'),
    item(2, 'Shot review', '13:30', '14:30', 'event', 'health'),
    item(2, 'Render draft', '16:00', '17:00', 'run'),
];
