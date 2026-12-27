// The person's changes, kept apart from the rows the page was loaded with. What shows is always worked out as
// loaded rows, then what the server has confirmed since, then what is still being saved. So a refusal takes back
// exactly its own change, a late reply cannot revive anything, and an old page never hides a newer change.

import type { Task, TaskFile } from '@/types';

export type Change<T> = { seq: number; id: string } & (
    | { type: 'put'; row: T }
    | { type: 'patch'; patch: Partial<T> }
    | { type: 'drop' }
);

export type Overlay<T> = {
    /** Not answered yet, oldest first. */
    pending: readonly Change<T>[];
    /** The last answer per id: the row as saved, or null once it is gone. `at` is when it came. */
    known: ReadonlyMap<string, { row: T | null; at: number }>;
};

export function begin<T>(overlay: Overlay<T>, change: Change<T>): Overlay<T> {
    return { ...overlay, pending: [...overlay.pending, change] };
}

/**
 * The server has answered `change`. `row` is what it now holds, null when the item is gone, undefined when the answer
 * said nothing about it. A new item gets its real id here, and later changes made to it before that follow.
 */
export function settle<T extends { id: string }>(
    overlay: Overlay<T>,
    { seq, id, row, at }: { seq: number; id: string; row: T | null | undefined; at: number },
): Overlay<T> {
    const pending = overlay.pending.filter((change) => change.seq !== seq);
    if (row === undefined) return { ...overlay, pending };

    const realId = row?.id ?? id;
    return {
        pending: pending.map((change) => (change.id === id ? { ...change, id: realId } : change)),
        known: new Map(overlay.known).set(realId, { row, at }),
    };
}

/**
 * The server has told us, not the person's own request, what an item is now: the row, or null once it is gone. Whatever
 * the person has still pending stays on top of it, so an edit not yet saved is not lost.
 */
export function learn<T>(overlay: Overlay<T>, { id, row, at }: { id: string; row: T | null; at: number }): Overlay<T> {
    return { ...overlay, known: new Map(overlay.known).set(id, { row, at }) };
}

/** The rows to show over `rows`, which the page asked for at `askedAt`. */
export function rowsWith<T extends { id: string }>(
    { rows, askedAt }: { rows: readonly T[]; askedAt: number },
    overlay: Overlay<T>,
): ReadonlyMap<string, T> {
    const shown = new Map(rows.map((row) => [row.id, row]));
    for (const [id, { row, at }] of overlay.known) {
        if (at < askedAt) continue;
        if (row === null) shown.delete(id);
        else shown.set(id, row);
    }
    for (const change of overlay.pending) {
        if (change.type === 'drop') shown.delete(change.id);
        else if (change.type === 'put') shown.set(change.id, change.row);
        else {
            const row = shown.get(change.id);
            if (row !== undefined) shown.set(change.id, { ...row, ...change.patch });
        }
    }
    return shown;
}

/** A file attached or removed, as the server has confirmed it. */
export type FileChange = { taskId: string; at: number } & ({ added: TaskFile } | { removed: string });

/** The tasks with their confirmed file changes, unless a newer row already says how things stand. */
export function withFiles(
    rows: ReadonlyMap<string, Task>,
    changes: readonly FileChange[],
    { askedAt, known }: { askedAt: number; known: Overlay<Task>['known'] },
): ReadonlyMap<string, Task> {
    const shown = new Map(rows);
    for (const change of changes) {
        const task = shown.get(change.taskId);
        if (task === undefined || change.at < askedAt || (known.get(change.taskId)?.at ?? 0) > change.at) continue;
        const gone = 'added' in change ? change.added.id : change.removed;
        const files = task.files.filter((file) => file.id !== gone);
        shown.set(task.id, { ...task, files: 'added' in change ? [...files, change.added] : files });
    }
    return shown;
}

export function isGone<T>(overlay: Overlay<T>, id: string): boolean {
    const last = overlay.pending.findLast((change) => change.id === id && change.type !== 'patch');
    return last === undefined ? overlay.known.get(id)?.row === null : last.type === 'drop';
}
