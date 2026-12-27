import { expect, it } from 'vitest';
import { groupTasks, listable } from './groups';
import type { Task } from '@/types';

const done = (id: string, doneAt: string): Task => ({
    id,
    title: id,
    status: 'done',
    dueOn: null,
    startMinute: null,
    durationMinutes: null,
    tag: null,
    doneAt,
    files: [],
});

const doneIds = (tasks: readonly Task[]) =>
    groupTasks(tasks, '2026-12-30')
        .find((group) => group.key === 'done')
        ?.tasks.map((task) => task.id);

it('lists done tasks latest first', () => {
    const tasks = [
        done('b', '2026-12-28T10:00:00Z'),
        done('c', '2026-12-29T10:00:00.500Z'),
        done('a', '2026-12-29T10:00:00Z'),
    ];

    expect(doneIds(tasks)).toEqual(['c', 'a', 'b']);
});

it('keeps a done task of an older week out of the list until its page is loaded', () => {
    const loaded = [done('new', '2026-12-29T10:00:00Z'), done('older', '2026-12-20T10:00:00Z')];
    const all = [...loaded, done('ancient', '2026-01-05T10:00:00Z'), done('just now', '2026-12-30T10:00:00Z')];

    expect(doneIds(listable(all, { loaded, more: true }))).toEqual(['just now', 'new', 'older']);
    expect(doneIds(listable(all, { loaded, more: false }))).toContain('ancient');
});
