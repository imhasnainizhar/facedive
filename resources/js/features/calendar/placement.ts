import { MINUTES_PER_DAY, weekDays } from './dates';
import type { IsoDate } from './dates';
import { kindName } from './kinds';
import type { ItemKind } from './kinds';
import { wallAt, wallLine } from './zone';
import type { Event, Tag, Task } from '@/types';

export const DEFAULT_TASK_MINUTES = 60;
/** Items shorter than this are drawn this tall, so they still lay out beside what is near them. */
export const MIN_DRAWN_MINUTES = 20;

export type Placed = {
    key: string;
    kind: ItemKind;
    id: string;
    title: string;
    startMinute: number;
    endMinute: number;
    done: boolean;
    tag: Tag | null;
    /** What a screen reader hears first, for example "Task" or "Google Calendar event". */
    kindName: string;
    /** Place in the row of items sharing a time, and how many there are, so each gets its own column. */
    lane: number;
    lanes: number;
};

export type DayColumn = { date: IsoDate; allDay: Task[]; placed: Placed[] };

function taskSegment(task: Task): Omit<Placed, 'lane' | 'lanes'> | null {
    if (task.dueOn === null || task.startMinute === null) return null;
    const start = Math.max(0, Math.min(MINUTES_PER_DAY - 1, task.startMinute));
    // A task ends by midnight of its own day (BR-TSK-05): the day number never moves, only the end is capped.
    const end = Math.min(MINUTES_PER_DAY, start + (task.durationMinutes ?? DEFAULT_TASK_MINUTES));
    return {
        key: `task-${task.id}`,
        kind: 'task',
        id: task.id,
        title: task.title,
        startMinute: start,
        endMinute: end,
        done: task.status === 'done',
        tag: task.tag,
        kindName: kindName('task', null),
    };
}

/** The part of an event on each day of the week, from the person's own wall clock at each end. */
function eventSegments(
    event: Event,
    days: readonly IsoDate[],
    timeZone: string,
): Map<IsoDate, Omit<Placed, 'lane' | 'lanes'>> {
    const found = new Map<IsoDate, Omit<Placed, 'lane' | 'lanes'>>();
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
            tag: null,
            kindName: kindName('event', event.source),
        });
    }
    return found;
}

/** Gives every item in one day its column: items that overlap in time sit side by side and never cover each other. */
export function layoutLanes(items: readonly Omit<Placed, 'lane' | 'lanes'>[]): Placed[] {
    const sorted = [...items].sort(
        (a, b) => a.startMinute - b.startMinute || b.endMinute - a.endMinute || a.key.localeCompare(b.key),
    );
    const result: Placed[] = [];
    let cluster: Placed[] = [];
    let clusterEnd = 0;
    let laneEnds: number[] = [];

    const close = () => {
        for (const item of cluster) item.lanes = laneEnds.length;
        result.push(...cluster);
        cluster = [];
        laneEnds = [];
        clusterEnd = 0;
    };

    for (const item of sorted) {
        if (cluster.length > 0 && item.startMinute >= clusterEnd) close();
        const drawnEnd = Math.max(item.endMinute, item.startMinute + MIN_DRAWN_MINUTES);
        let lane = laneEnds.findIndex((end) => end <= item.startMinute);
        if (lane === -1) lane = laneEnds.length;
        laneEnds[lane] = drawnEnd;
        cluster.push({ ...item, lane, lanes: 1 });
        clusterEnd = Math.max(clusterEnd, drawnEnd);
    }
    close();
    return result;
}

export function buildWeek({
    weekStart,
    tasks,
    events,
    timeZone,
}: {
    weekStart: IsoDate;
    tasks: readonly Task[];
    events: readonly Event[];
    timeZone: string;
}): DayColumn[] {
    const days = weekDays(weekStart);
    const timed = new Map<IsoDate, Omit<Placed, 'lane' | 'lanes'>[]>(days.map((day) => [day, []]));
    const allDay = new Map<IsoDate, Task[]>(days.map((day) => [day, []]));

    for (const task of tasks) {
        if (task.dueOn === null) continue;
        const segment = taskSegment(task);
        if (segment === null) allDay.get(task.dueOn)?.push(task);
        else timed.get(task.dueOn)?.push(segment);
    }
    for (const event of events) {
        for (const [date, segment] of eventSegments(event, days, timeZone)) timed.get(date)?.push(segment);
    }

    return days.map((date) => ({
        date,
        allDay: allDay.get(date) ?? [],
        placed: layoutLanes(timed.get(date) ?? []),
    }));
}
