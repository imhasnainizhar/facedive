import { addDays, DEFAULT_START_MINUTE, weekStartOf } from './dates';
import type { IsoDate } from './dates';
import { wallAt } from './zone';
import type { Wall } from './zone';
import type { Reported, Run, Task } from '@/types';

export type GroupKey = 'overdue' | 'today' | 'week' | 'later' | 'none' | 'done';

export type TaskGroup = {
    key: GroupKey;
    label: string;
    tasks: Task[];
    /** The date and time a task added from this group starts with. */
    seed: { dueOn: IsoDate | null };
};

const LABELS: Record<GroupKey, string> = {
    overdue: 'Overdue',
    today: 'Today',
    week: 'This week',
    later: 'Later',
    none: 'No date',
    done: 'Done',
};

function byDay(a: Task, b: Task): number {
    return (
        (a.dueOn ?? '').localeCompare(b.dueOn ?? '') ||
        (a.startMinute ?? 9999) - (b.startMinute ?? 9999) ||
        a.title.localeCompare(b.title)
    );
}

function latestDone(a: Task, b: Task): number {
    return doneTime(b) - doneTime(a);
}

function doneTime(task: Task): number {
    return task.doneAt === null ? 0 : Date.parse(task.doneAt);
}

/**
 * The tasks the list may show. Done is loaded in pages, latest first; a done task the page knows only from an older
 * week waits for its own page, so Done has no gaps (BH-TSK-18).
 */
export function listable(
    tasks: readonly Task[],
    { loaded, more }: { loaded: readonly Task[]; more: boolean },
): readonly Task[] {
    if (!more) return tasks;
    const oldest = Math.min(...loaded.filter((task) => task.status === 'done').map(doneTime));
    return tasks.filter((task) => task.status === 'todo' || doneTime(task) >= oldest);
}

function groupOf(task: Task, today: IsoDate, weekEnd: IsoDate): GroupKey {
    if (task.status === 'done') return 'done';
    if (task.dueOn === null) return 'none';
    if (task.dueOn < today) return 'overdue';
    if (task.dueOn === today) return 'today';
    return task.dueOn <= weekEnd ? 'week' : 'later';
}

function sorted(key: GroupKey, tasks: Task[]): Task[] {
    if (key === 'none') return tasks;
    return [...tasks].sort(key === 'done' ? latestDone : byDay);
}

/**
 * The list's groups (BH-TSK-15, BH-TSK-16). "This week" ends on the Sunday of the week that holds today, not seven
 * days from today, so next Monday is Later. Empty groups are hidden, except Today.
 */
export function groupTasks(tasks: readonly Task[], today: IsoDate): TaskGroup[] {
    const weekEnd = addDays(weekStartOf(today), 6);
    const buckets: Record<GroupKey, Task[]> = { overdue: [], today: [], week: [], later: [], none: [], done: [] };
    for (const task of tasks) buckets[groupOf(task, today, weekEnd)].push(task);

    const tomorrow = addDays(today, 1);
    const seeds: Record<GroupKey, IsoDate | null> = {
        overdue: today,
        today,
        week: tomorrow <= weekEnd ? tomorrow : today,
        later: addDays(weekEnd, 1),
        none: null,
        done: null,
    };

    const order: GroupKey[] = ['overdue', 'today', 'week', 'later', 'none', 'done'];
    return order
        .filter((key) => key === 'today' || buckets[key].length > 0)
        .map((key) => ({
            key,
            label: LABELS[key],
            tasks: sorted(key, buckets[key]),
            seed: { dueOn: seeds[key] },
        }));
}

/** A run in the list: when it starts on the person's own clock. */
export type RunRow = { run: Run; date: IsoDate; minute: number };

/** The runs that start on `days`, in the order they start. */
export function runRows(runs: readonly Run[], days: readonly IsoDate[], timeZone: string): RunRow[] {
    return runs
        .flatMap((run) => {
            const startsAt = Date.parse(run.startsAt);
            if (Number.isNaN(startsAt)) return [];
            const { date, minute } = wallAt(startsAt, timeZone);
            return days.includes(date) ? [{ run, date, minute, startsAt }] : [];
        })
        .sort((a, b) => a.startsAt - b.startsAt)
        .map(({ run, date, minute }) => ({ run, date, minute }));
}

/** A reported schedule in the list, at its next time on the person's own clock. */
export type ReportedRow = { schedule: Reported; date: IsoDate; minute: number };

export function reportedRows(reported: readonly Reported[], days: readonly IsoDate[], timeZone: string): ReportedRow[] {
    return [...reported]
        .sort((a, b) => Date.parse(a.nextAt) - Date.parse(b.nextAt))
        .flatMap((schedule) => {
            const nextAt = Date.parse(schedule.nextAt);
            if (Number.isNaN(nextAt)) return [];
            const { date, minute } = wallAt(nextAt, timeZone);
            return days.includes(date) ? [{ schedule, date, minute }] : [];
        });
}

const SOON_MINUTES = 5;
const SLOT_MINUTES = 15;
const LAST_SLOT = 1440 - SLOT_MINUTES;

/** Where a new run starts when nothing says: 09:00, or later today the first quarter hour that is far enough ahead. */
export function suggestedRunMinute(date: IsoDate, now: Wall | null): number {
    if (now === null || now.date !== date) return DEFAULT_START_MINUTE;
    return Math.min(LAST_SLOT, Math.ceil((now.minute + SOON_MINUTES) / SLOT_MINUTES) * SLOT_MINUTES);
}
