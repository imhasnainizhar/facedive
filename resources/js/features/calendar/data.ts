// The week's tasks and events as the page holds them. Changes show at once, then wait for the server; a refusal puts
// the old value back and says why. Calendar and List both read from here, so a change in one is in the other.

import { useCallback, useRef, useState } from 'react';
import { api } from './api';
import type { EventFields, Outcome, TaskFields } from './api';
import type { CalendarProps, Event, Limit, Task } from '@/types';

type Items = { tasks: ReadonlyMap<string, Task>; events: ReadonlyMap<string, Event>; limit: Limit | null };

function fromProps(props: CalendarProps): Items {
    const tasks = new Map<string, Task>();
    for (const task of [...props.listTasks, ...props.tasks]) tasks.set(task.id, task);
    return { tasks, events: new Map(props.events.map((event) => [event.id, event])), limit: props.limit };
}

function without<T>(map: ReadonlyMap<string, T>, id: string): Map<string, T> {
    const next = new Map(map);
    next.delete(id);
    return next;
}

function withEntry<T>(map: ReadonlyMap<string, T>, id: string, value: T): Map<string, T> {
    return new Map(map).set(id, value);
}

type Removed = { kind: 'task'; task: Task } | { kind: 'event'; event: Event };

export type CalendarData = {
    tasks: readonly Task[];
    events: readonly Event[];
    limit: Limit | null;
    createTask: (key: string, fields: TaskFields) => Promise<Outcome>;
    updateTask: (task: Task, patch: Partial<TaskFields> & { status?: Task['status'] }) => Promise<Outcome>;
    createEvent: (key: string, fields: EventFields) => Promise<Outcome>;
    updateEvent: (event: Event, patch: Partial<EventFields>) => Promise<Outcome>;
    remove: (kind: 'task' | 'event', id: string) => Promise<Outcome>;
    restore: (kind: 'task' | 'event', id: string) => Promise<Outcome>;
};

export function useCalendarData(props: CalendarProps): CalendarData {
    const [items, setItems] = useState(() => fromProps(props));
    const [seen, setSeen] = useState(props);
    const removed = useRef(new Map<string, Removed>());

    // The server's answer wins whenever the page is visited again (a new week, a reload).
    if (
        seen !== props &&
        (seen.tasks !== props.tasks ||
            seen.listTasks !== props.listTasks ||
            seen.events !== props.events ||
            seen.limit !== props.limit)
    ) {
        setSeen(props);
        setItems(fromProps(props));
    }

    const putTask = useCallback(
        (task: Task) => setItems((now) => ({ ...now, tasks: withEntry(now.tasks, task.id, task) })),
        [],
    );
    const dropTask = useCallback((id: string) => setItems((now) => ({ ...now, tasks: without(now.tasks, id) })), []);
    const putEvent = useCallback(
        (event: Event) => setItems((now) => ({ ...now, events: withEntry(now.events, event.id, event) })),
        [],
    );
    const dropEvent = useCallback((id: string) => setItems((now) => ({ ...now, events: without(now.events, id) })), []);

    const createTask = useCallback(
        async (key: string, fields: TaskFields): Promise<Outcome> => {
            putTask({ id: key, status: 'todo', ...fields });
            const result = await api.createTask(key, fields);
            dropTask(key);
            if (!result.ok) return result;
            putTask(result.value.task);
            if (result.value.limit !== null) setItems((now) => ({ ...now, limit: result.value.limit }));
            return { ok: true, value: undefined };
        },
        [putTask, dropTask],
    );

    const updateTask = useCallback(
        async (task: Task, patch: Partial<TaskFields> & { status?: Task['status'] }): Promise<Outcome> => {
            putTask({ ...task, ...patch });
            const result = await api.updateTask(task.id, patch);
            if (!result.ok) {
                putTask(task);
                return result;
            }
            putTask(result.value.task);
            return { ok: true, value: undefined };
        },
        [putTask],
    );

    const createEvent = useCallback(
        async (key: string, fields: EventFields): Promise<Outcome> => {
            putEvent({ id: key, source: 'own', ...fields });
            const result = await api.createEvent(key, fields);
            dropEvent(key);
            if (!result.ok) return result;
            putEvent(result.value);
            return { ok: true, value: undefined };
        },
        [putEvent, dropEvent],
    );

    const updateEvent = useCallback(
        async (event: Event, patch: Partial<EventFields>): Promise<Outcome> => {
            putEvent({ ...event, ...patch });
            const result = await api.updateEvent(event.id, patch);
            if (!result.ok) {
                putEvent(event);
                return result;
            }
            putEvent(result.value);
            return { ok: true, value: undefined };
        },
        [putEvent],
    );

    const remove = useCallback(
        async (kind: 'task' | 'event', id: string): Promise<Outcome> => {
            if (kind === 'task') {
                const task = items.tasks.get(id);
                if (task === undefined) return { ok: false, message: 'That task is already gone.', code: null };
                removed.current.set(id, { kind, task });
                dropTask(id);
                const result = await api.deleteTask(id);
                if (!result.ok) {
                    removed.current.delete(id);
                    putTask(task);
                }
                return result;
            }
            const event = items.events.get(id);
            if (event === undefined) return { ok: false, message: 'That event is already gone.', code: null };
            removed.current.set(id, { kind, event });
            dropEvent(id);
            const result = await api.deleteEvent(id);
            if (!result.ok) {
                removed.current.delete(id);
                putEvent(event);
            }
            return result;
        },
        [items, dropTask, putTask, dropEvent, putEvent],
    );

    const restore = useCallback(
        async (kind: 'task' | 'event', id: string): Promise<Outcome> => {
            const gone = removed.current.get(id);
            if (gone === undefined) return { ok: false, message: 'There is nothing to bring back.', code: null };
            if (gone.kind === 'task') putTask(gone.task);
            else putEvent(gone.event);

            const result = kind === 'task' ? await api.restoreTask(id) : await api.restoreEvent(id);
            if (!result.ok) {
                if (gone.kind === 'task') dropTask(id);
                else dropEvent(id);
                return result;
            }
            removed.current.delete(id);
            if ('task' in result.value) putTask(result.value.task);
            else putEvent(result.value);
            return { ok: true, value: undefined };
        },
        [putTask, dropTask, putEvent, dropEvent],
    );

    return {
        tasks: [...items.tasks.values()],
        events: [...items.events.values()],
        limit: items.limit,
        createTask,
        updateTask,
        createEvent,
        updateEvent,
        remove,
        restore,
    };
}
