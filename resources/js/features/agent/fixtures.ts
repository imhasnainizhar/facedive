import type { Change, Task, Turn } from '@/types';

export const task = (over: Partial<Task> & Pick<Task, 'id'>): Task => ({
    title: over.id,
    status: 'todo',
    dueOn: null,
    startMinute: null,
    durationMinutes: null,
    tag: null,
    doneAt: null,
    files: [],
    ...over,
});

export const change = (over: Partial<Change> & Pick<Change, 'id'>): Change => ({
    action: 'edit',
    itemKind: 'task',
    itemId: over.item?.id ?? 'a',
    title: 'Call Bob',
    detail: 'Moved',
    state: 'applied',
    undoable: true,
    item: task({ id: 'a' }),
    ...over,
});

export const turn = (over: Partial<Turn> & Pick<Turn, 'id'>, ...changes: Change[]): Turn => ({
    chatId: 'c1',
    message: 'Move my call',
    status: 'running',
    activity: null,
    parts: changes.map((each) => ({ kind: 'change', change: each })),
    notice: null,
    draftWeek: null,
    createdAt: '2026-12-26T09:00:00Z',
    ...over,
});
