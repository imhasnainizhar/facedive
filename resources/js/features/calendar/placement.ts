import { DEFAULT_TASK_MINUTES, MINUTES_PER_DAY, weekDays } from './dates';
import type { IsoDate } from './dates';
import type { IconName } from '@/components/ui';
import type { RunFace } from '@/features/runs/RunBlock';
import { KINDS, REPORTED_KIND, RUN_KIND, SUGGESTION_KIND, runKey } from './kinds';
import type { CalendarKind } from './kinds';
import { wallAt, wallLine } from './zone';
import type { Event, Reported, Run, Suggestion, Task } from '@/types';

/** Items shorter than this are drawn this tall, so they still lay out beside what is near them. */
export const MIN_DRAWN_MINUTES = 20;
/** An event that fills this much of a day goes to the all-day row, so it does not squeeze that day's tasks. */
const LONG_EVENT_MINUTES = 720;
/** A run is drawn this tall at its start; it has no planned length (docs/architecture/runs.md). */
export const RUN_DRAWN_MINUTES = 30;
/** Tall enough for two lines: whose schedule it is, then its name. */
export const REPORTED_DRAWN_MINUTES = 45;
/** What a "+N" button takes up in the hours, at its tallest: 44 pixels. */
const MORE_MINUTES = 50;

/** Where a "+N" button for items starting at `startMinute` is drawn: late in the day it is moved up to stay inside. */
function buttonAt(startMinute: number): number {
    return Math.min(startMinute, MINUTES_PER_DAY - MORE_MINUTES);
}

/** A stretch of one day. Of items that start together, a done one comes last. */
type Span = { key: string; startMinute: number; endMinute: number; done?: boolean };
/** Place in the row of items sharing a time, and how many there are, so each gets its own column. */
type Lane = {
    lane: number;
    lanes: number;
    /** The same for items that overlap, directly or through others. */
    cluster: number;
};

/** The part of an item on one day, in the hours or in the all-day row; 0 to 1440 is the whole day. */
export type DayItem = Span & {
    kind: CalendarKind;
    id: string;
    title: string;
    done: boolean;
    /** What a screen reader hears first, for example "Task" or "Google Calendar event". */
    kindName: string;
    /** Null for an item with a checkbox. */
    icon: IconName | null;
    /** The background of the block. */
    look: string;
    /** Set for an agent run: its mark is drawn in place of the checkbox. */
    run?: RunFace;
    /** Set for a reported schedule: all that is said about it, shown and read out in place of the title alone. */
    reported?: string;
};

export type Placed = DayItem & Lane;

export type DayColumn = { date: IsoDate; allDay: DayItem[]; placed: Placed[] };

/** A task's stretch of its day; the whole day when it has no start time. */
function taskItem(task: Task): DayItem {
    const timed = task.startMinute !== null;
    const start = Math.max(0, Math.min(MINUTES_PER_DAY - 1, task.startMinute ?? 0));
    // A task ends by midnight of its own day (BR-TSK-05): the day number never moves, only the end is capped.
    const end = timed
        ? Math.min(MINUTES_PER_DAY, start + (task.durationMinutes ?? DEFAULT_TASK_MINUTES))
        : MINUTES_PER_DAY;
    return {
        key: `task-${task.id}`,
        kind: 'task',
        id: task.id,
        title: task.title,
        startMinute: start,
        endMinute: end,
        done: task.status === 'done',
        kindName: KINDS.task.spokenName(task),
        icon: KINDS.task.icon(task),
        look: KINDS.task.look(task),
    };
}

/** The part of an event on each day of the week, from the person's own wall clock at each end. */
function eventItems(event: Event, days: readonly IsoDate[], timeZone: string): Map<IsoDate, DayItem> {
    const found = new Map<IsoDate, DayItem>();
    const startsAt = Date.parse(event.startsAt);
    const endsAt = Date.parse(event.endsAt);
    if (Number.isNaN(startsAt) || Number.isNaN(endsAt)) return found;

    const startLine = wallLine(wallAt(startsAt, timeZone));
    const endLine = Math.max(wallLine(wallAt(endsAt, timeZone)), startLine + 5);

    for (const date of days) {
        const dayStart = wallLine({ date, minute: 0 });
        const from = Math.max(startLine, dayStart);
        const to = Math.min(endLine, dayStart + MINUTES_PER_DAY);
        if (from >= to) continue;
        found.set(date, {
            key: `event-${event.id}-${date}`,
            kind: 'event',
            id: event.id,
            title: event.title,
            startMinute: from - dayStart,
            endMinute: to - dayStart,
            done: false,
            kindName: KINDS.event.spokenName(event),
            icon: KINDS.event.icon(event),
            look: KINDS.event.look(event),
        });
    }
    return found;
}

/** A run's block on the day it starts, in the person's own time; null when that is not one of `days`. */
function runItem(run: Run, days: readonly IsoDate[], timeZone: string): { date: IsoDate; item: DayItem } | null {
    const startsAt = Date.parse(run.startsAt);
    if (Number.isNaN(startsAt)) return null;
    const { date, minute } = wallAt(startsAt, timeZone);
    if (!days.includes(date)) return null;
    return {
        date,
        item: {
            key: `run-${runKey(run)}`,
            kind: 'run',
            id: runKey(run),
            title: run.title,
            startMinute: minute,
            endMinute: Math.min(MINUTES_PER_DAY, minute + RUN_DRAWN_MINUTES),
            done: false,
            kindName: RUN_KIND.spokenName(run),
            icon: RUN_KIND.icon(run),
            look: RUN_KIND.look(run),
            run: { state: run.state, power: run.power, stopping: run.stopping },
        },
    };
}

function suggestionItem(suggestion: Suggestion): DayItem {
    const start = Math.max(0, Math.min(MINUTES_PER_DAY - 1, suggestion.startMinute));
    return {
        key: `suggestion-${suggestion.id}`,
        kind: 'suggestion',
        id: suggestion.id,
        title: suggestion.title,
        startMinute: start,
        endMinute: Math.min(MINUTES_PER_DAY, start + suggestion.durationMinutes),
        done: false,
        kindName: SUGGESTION_KIND.spokenName,
        icon: SUGGESTION_KIND.icon,
        look: SUGGESTION_KIND.look,
    };
}

/** A reported schedule's block at its next time; null when that is not one of `days`. */
function reportedItem(
    schedule: Reported,
    days: readonly IsoDate[],
    timeZone: string,
): { date: IsoDate; item: DayItem } | null {
    const nextAt = Date.parse(schedule.nextAt);
    if (Number.isNaN(nextAt)) return null;
    const { date, minute } = wallAt(nextAt, timeZone);
    if (!days.includes(date)) return null;
    const words = REPORTED_KIND.words(schedule);
    return {
        date,
        item: {
            key: `reported-${schedule.id}`,
            kind: 'reported',
            id: schedule.id,
            title: schedule.name,
            startMinute: minute,
            endMinute: Math.min(MINUTES_PER_DAY, minute + REPORTED_DRAWN_MINUTES),
            done: false,
            kindName: 'Reported schedule',
            icon: REPORTED_KIND.icon,
            look: REPORTED_KIND.look,
            reported: words,
        },
    };
}

function doneLast(a: { done?: boolean }, b: { done?: boolean }): number {
    return Number(a.done ?? false) - Number(b.done ?? false);
}

function drawnEnd({ startMinute, endMinute }: Span): number {
    return Math.max(endMinute, startMinute + MIN_DRAWN_MINUTES);
}

/** Gives every item in one day its column: items that overlap in time sit side by side and never cover each other. */
export function layoutLanes<T extends Span>(items: readonly T[]): (T & Lane)[] {
    const sorted = [...items].sort(
        (a, b) =>
            a.startMinute - b.startMinute || doneLast(a, b) || b.endMinute - a.endMinute || a.key.localeCompare(b.key),
    );
    const result: (T & Lane)[] = [];
    let cluster: (T & Lane)[] = [];
    let clusters = 0;
    let clusterEnd = 0;
    let laneEnds: number[] = [];

    const close = () => {
        for (const item of cluster) item.lanes = laneEnds.length;
        result.push(...cluster);
        cluster = [];
        laneEnds = [];
        clusters += 1;
        clusterEnd = 0;
    };

    for (const item of sorted) {
        if (cluster.length > 0 && item.startMinute >= clusterEnd) close();
        const end = drawnEnd(item);
        let lane = laneEnds.findIndex((taken) => taken <= item.startMinute);
        if (lane === -1) lane = laneEnds.length;
        laneEnds[lane] = end;
        cluster.push({ ...item, lane, lanes: 1, cluster: clusters });
        clusterEnd = Math.max(clusterEnd, end);
    }
    close();
    return result;
}

/** Items with no room beside the others, behind one "+N" button at `startMinute`. */
export type More<T> = { startMinute: number; items: T[] };

/**
 * Keeps at most `max` items side by side. The rest go behind buttons near where they start, and every item that would
 * reach a button is marked `besideMore`, so it can leave room for it.
 */
export function fitLanes<T extends Span & Lane>(
    items: readonly T[],
    max: number,
): { shown: (T & { besideMore: boolean })[]; more: More<T>[] } {
    const more: More<T>[] = [];
    for (const item of items) {
        if (item.lane < max) continue;
        const near = more.at(-1);
        if (near !== undefined && buttonAt(item.startMinute) < buttonAt(near.startMinute) + MORE_MINUTES) {
            near.items.push(item);
        } else {
            more.push({ startMinute: item.startMinute, items: [item] });
        }
    }

    const reaches = (item: T) =>
        more.some(({ startMinute }) => {
            const top = buttonAt(startMinute);
            return item.startMinute < top + MORE_MINUTES && drawnEnd(item) > top;
        });
    const besideMore = new Set(items.filter(reaches).map((item) => item.cluster));

    return {
        shown: items
            .filter((item) => item.lane < max)
            .map((item) => ({
                ...item,
                lanes: Math.min(item.lanes, max),
                besideMore: besideMore.has(item.cluster),
            })),
        more,
    };
}

export function buildWeek({
    weekStart,
    tasks,
    events,
    runs = [],
    reported = [],
    suggestions = [],
    timeZone,
}: {
    weekStart: IsoDate;
    tasks: readonly Task[];
    events: readonly Event[];
    runs?: readonly Run[];
    reported?: readonly Reported[];
    suggestions?: readonly Suggestion[];
    timeZone: string;
}): DayColumn[] {
    const days = weekDays(weekStart);
    const timed = new Map<IsoDate, DayItem[]>(days.map((day) => [day, []]));
    const allDay = new Map<IsoDate, DayItem[]>(days.map((day) => [day, []]));

    for (const event of events) {
        for (const [date, item] of eventItems(event, days, timeZone)) {
            const long = event.allDay || item.endMinute - item.startMinute >= LONG_EVENT_MINUTES;
            (long ? allDay : timed).get(date)?.push(item);
        }
    }
    for (const run of runs) {
        const placed = runItem(run, days, timeZone);
        if (placed !== null) timed.get(placed.date)?.push(placed.item);
    }
    for (const schedule of reported) {
        const placed = reportedItem(schedule, days, timeZone);
        if (placed !== null) timed.get(placed.date)?.push(placed.item);
    }
    for (const suggestion of suggestions) timed.get(suggestion.dueOn)?.push(suggestionItem(suggestion));
    for (const task of tasks) {
        if (task.dueOn !== null) (task.startMinute === null ? allDay : timed).get(task.dueOn)?.push(taskItem(task));
    }

    return days.map((date) => ({
        date,
        allDay: (allDay.get(date) ?? []).sort(doneLast),
        placed: layoutLanes(timed.get(date) ?? []),
    }));
}
