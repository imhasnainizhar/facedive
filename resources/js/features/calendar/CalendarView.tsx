import { router } from '@inertiajs/react';
import { useEffect, useMemo, useState } from 'react';
import type { KeyboardEvent } from 'react';
import { Button, Icon, useToast } from '@/components/ui';
import type { Outcome } from './api';
import { addDays, weekRangeLabel, weekStartOf } from './dates';
import type { IsoDate } from './dates';
import { eventFieldsOf, taskFieldsOf } from './form';
import { groupTasks } from './groups';
import { ItemPanel } from './ItemPanel';
import type { PanelTarget, Submission } from './ItemPanel';
import { KIND_LABEL } from './kinds';
import type { ItemKind } from './kinds';
import { ListView } from './ListView';
import { buildWeek } from './placement';
import { useCalendarData } from './data';
import { WeekGrid } from './WeekGrid';
import { wallAt } from './zone';
import type { Wall } from './zone';
import type { CalendarProps, Task } from '@/types';

export type CalendarMode = 'calendar' | 'list';

const UNDO_MS = 10_000;

function useNow(timeZone: string): Wall | null {
    const [now, setNow] = useState<Wall | null>(null);
    useEffect(() => {
        const tick = () => setNow(wallAt(Date.now(), timeZone));
        tick();
        const timer = window.setInterval(tick, 30_000);
        return () => window.clearInterval(timer);
    }, [timeZone]);
    return now;
}

function IconButton({
    label,
    icon,
    onClick,
}: {
    label: string;
    icon: 'chevron-left' | 'chevron-right';
    onClick: () => void;
}) {
    return (
        <button
            type="button"
            aria-label={label}
            onClick={onClick}
            className="grid size-7 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:size-11"
        >
            <Icon name={icon} size={16} />
        </button>
    );
}

function Tab({
    id,
    label,
    icon,
    on,
    onSelect,
    onKey,
}: {
    id: CalendarMode;
    label: string;
    icon: 'calendar' | 'list';
    on: boolean;
    onSelect: () => void;
    onKey: (event: KeyboardEvent) => void;
}) {
    return (
        <button
            type="button"
            role="tab"
            id={`tab-${id}`}
            aria-selected={on}
            aria-controls="calendar-view"
            tabIndex={on ? 0 : -1}
            onClick={onSelect}
            onKeyDown={onKey}
            className={`flex h-9 items-center gap-1.5 border-b-2 px-2.5 text-ui font-medium hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:min-h-11 ${on ? 'border-text text-text' : 'border-transparent text-secondary'}`}
        >
            <Icon name={icon} size={16} />
            {label}
        </button>
    );
}

export function CalendarView({ view, timeZone, ...props }: CalendarProps & { view: CalendarMode; timeZone: string }) {
    const { weekStart, today } = props;
    const data = useCalendarData(props);
    const toast = useToast();
    const now = useNow(timeZone);
    const [panel, setPanel] = useState<{ id: number; target: PanelTarget } | null>(null);

    const columns = useMemo(
        () => buildWeek({ weekStart, tasks: data.tasks, events: data.events, timeZone }),
        [weekStart, data.tasks, data.events, timeZone],
    );
    const groups = useMemo(() => groupTasks(data.tasks, today), [data.tasks, today]);
    const taskById = useMemo(() => new Map(data.tasks.map((task) => [task.id, task])), [data.tasks]);

    function visit(next: { week?: IsoDate; view?: CalendarMode }) {
        const week = next.week ?? weekStart;
        const target = next.view ?? view;
        // Changing only the view keeps the week's items; a new week asks the server for it.
        router.get(
            '/calendar',
            { week, view: target },
            { preserveState: true, preserveScroll: true, ...(next.week === undefined ? { only: ['weekStart'] } : {}) },
        );
    }

    function open(target: PanelTarget) {
        setPanel((current) => ({ id: (current?.id ?? 0) + 1, target }));
    }

    function openTask(task: Task) {
        open({ mode: 'edit', kind: 'task', task });
    }

    function openItem({ kind, id }: { kind: ItemKind; id: string }) {
        if (kind === 'task') {
            const task = taskById.get(id);
            if (task !== undefined) openTask(task);
            return;
        }
        const event = data.events.find((item) => item.id === id);
        if (event !== undefined) open({ mode: 'edit', kind: 'event', event });
    }

    function report(outcome: Outcome) {
        if (!outcome.ok) toast.show({ message: outcome.message });
    }

    function toggle(id: string) {
        const task = taskById.get(id);
        if (task === undefined) return;
        void data.updateTask(task, { status: task.status === 'done' ? 'todo' : 'done' }).then(report);
    }

    function submit({ kind, values, key, target }: Submission): Promise<Outcome> {
        if (kind === 'task') {
            const fields = taskFieldsOf(values);
            return target.mode === 'edit' && target.kind === 'task'
                ? data.updateTask(target.task, { ...fields, status: values.status })
                : data.createTask(key, fields);
        }
        const fields = eventFieldsOf(values, timeZone);
        return target.mode === 'edit' && target.kind === 'event'
            ? data.updateEvent(target.event, fields)
            : data.createEvent(key, fields);
    }

    function remove(target: PanelTarget) {
        if (target.mode !== 'edit') return;
        const kind = target.kind;
        const id = target.kind === 'task' ? target.task.id : target.event.id;
        setPanel(null);
        const deleting = data.remove(kind, id);
        const shown = toast.show({
            message: `${KIND_LABEL[kind]} deleted`,
            durationMs: UNDO_MS,
            action: {
                label: 'Undo',
                onPress: () => {
                    void deleting.then((outcome) => (outcome.ok ? data.restore(kind, id) : outcome)).then(report);
                },
            },
        });
        void deleting.then((outcome) => {
            if (outcome.ok) return;
            toast.dismiss(shown);
            report(outcome);
        });
    }

    function onTabKey(event: KeyboardEvent) {
        if (['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(event.key)) {
            event.preventDefault();
            visit({ view: view === 'calendar' ? 'list' : 'calendar' });
        }
    }

    let selected: { kind: ItemKind; id: string } | null = null;
    if (panel !== null && panel.target.mode === 'edit') {
        selected =
            panel.target.kind === 'task'
                ? { kind: 'task', id: panel.target.task.id }
                : { kind: 'event', id: panel.target.event.id };
    }

    return (
        <div className="flex h-full min-h-[560px] flex-col px-4 pb-4 pt-5 md:px-12">
            <Icon name="calendar" size={40} strokeWidth={1.4} className="mb-1.5 text-secondary" />
            <h1 className="text-title text-text">My week</h1>

            <div className="mt-3.5 flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-b border-hairline">
                <div role="tablist" aria-label="View" className="flex items-center gap-1">
                    <Tab
                        id="calendar"
                        label="Calendar"
                        icon="calendar"
                        on={view === 'calendar'}
                        onSelect={() => visit({ view: 'calendar' })}
                        onKey={onTabKey}
                    />
                    <Tab
                        id="list"
                        label="List"
                        icon="list"
                        on={view === 'list'}
                        onSelect={() => visit({ view: 'list' })}
                        onKey={onTabKey}
                    />
                </div>
                <div className="flex items-center gap-1 pb-0.5">
                    {view === 'calendar' ? (
                        <>
                            <span className="hidden whitespace-nowrap px-1.5 text-ui tabular-nums text-secondary md:inline">
                                {weekRangeLabel(weekStart)}
                            </span>
                            <Button variant="text" onClick={() => visit({ week: weekStartOf(today) })}>
                                Today
                            </Button>
                            <IconButton
                                label="Previous week"
                                icon="chevron-left"
                                onClick={() => visit({ week: addDays(weekStart, -7) })}
                            />
                            <IconButton
                                label="Next week"
                                icon="chevron-right"
                                onClick={() => visit({ week: addDays(weekStart, 7) })}
                            />
                        </>
                    ) : null}
                    <Button
                        variant="primary"
                        className="ml-1.5"
                        onClick={() => open({ mode: 'create', kind: 'task', seed: { date: today, startMinute: null } })}
                    >
                        <Icon name="plus" size={14} strokeWidth={2.4} />
                        New
                    </Button>
                </div>
            </div>

            <div
                id="calendar-view"
                role="tabpanel"
                aria-labelledby={`tab-${view}`}
                className="flex min-h-0 flex-1 flex-col"
            >
                {view === 'calendar' ? (
                    <>
                        <p className="sr-only" aria-live="polite">
                            Week of {weekRangeLabel(weekStart)}
                        </p>
                        <WeekGrid
                            columns={columns}
                            today={today}
                            now={now}
                            selected={selected}
                            onSlot={(date, minute) =>
                                open({ mode: 'create', kind: 'task', seed: { date, startMinute: minute } })
                            }
                            onOpen={openItem}
                            onOpenTask={openTask}
                            onToggle={toggle}
                            isDone={(id) => taskById.get(id)?.status === 'done'}
                        />
                    </>
                ) : (
                    <div className="min-h-0 flex-1 overflow-y-auto">
                        <ListView
                            groups={groups}
                            onOpen={openTask}
                            onToggle={toggle}
                            onAdd={(group) =>
                                open({
                                    mode: 'create',
                                    kind: 'task',
                                    seed: { date: group.seed.dueOn ?? '', startMinute: null },
                                })
                            }
                        />
                    </div>
                )}
            </div>

            {panel === null ? null : (
                <ItemPanel
                    key={panel.id}
                    target={panel.target}
                    timeZone={timeZone}
                    today={today}
                    limit={data.limit}
                    onSubmit={submit}
                    onDelete={() => remove(panel.target)}
                    onClose={() => setPanel(null)}
                />
            )}
        </div>
    );
}
