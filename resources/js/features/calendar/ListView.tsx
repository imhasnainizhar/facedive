import { useState } from 'react';
import { Icon, cx } from '@/components/ui';
import { TaskCheckbox } from './Checkbox';
import { clock, durationLabel, shortDate } from './dates';
import type { GroupKey, TaskGroup } from './groups';
import { TagChip } from './tints';
import type { Task } from '@/types';

type Props = {
    groups: readonly TaskGroup[];
    onOpen: (task: Task) => void;
    onToggle: (id: string) => void;
    onAdd: (group: TaskGroup) => void;
};

function Row({ task, onOpen, onToggle }: { task: Task } & Pick<Props, 'onOpen' | 'onToggle'>) {
    const done = task.status === 'done';
    const timed = task.dueOn !== null && task.startMinute !== null;

    return (
        <li className="flex items-center gap-1 rounded-row pl-1 hover:bg-hover">
            <TaskCheckbox
                done={done}
                title={task.title}
                onToggle={() => onToggle(task.id)}
                className="size-7"
                boxClassName="size-4"
            />
            <button
                type="button"
                onClick={() => onOpen(task)}
                className="flex min-h-[34px] min-w-0 flex-1 items-center gap-2 rounded-row py-1 pl-1 pr-2 text-left text-ui focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:min-h-11"
            >
                <span className={cx('min-w-0 flex-1 break-words', done ? 'text-secondary line-through' : 'text-text')}>
                    {task.title}
                </span>
                <span className="w-24 shrink-0 whitespace-nowrap tabular-nums text-secondary">
                    {task.dueOn === null ? '' : shortDate(task.dueOn)}
                </span>
                <span className="hidden w-12 shrink-0 tabular-nums text-secondary md:block">
                    {timed && task.startMinute !== null ? clock(task.startMinute) : ''}
                </span>
                <span className="hidden w-[84px] shrink-0 whitespace-nowrap tabular-nums text-secondary md:block">
                    {timed && task.durationMinutes !== null ? durationLabel(task.durationMinutes) : ''}
                </span>
                <span className="hidden w-24 shrink-0 md:block">
                    {task.tag === null ? null : <TagChip tag={task.tag} />}
                </span>
            </button>
        </li>
    );
}

export function ListView({ groups, onOpen, onToggle, onAdd }: Props) {
    const [closed, setClosed] = useState<ReadonlySet<GroupKey>>(new Set());

    function toggle(key: GroupKey) {
        setClosed((now) => {
            const next = new Set(now);
            if (next.has(key)) next.delete(key);
            else next.add(key);
            return next;
        });
    }

    return (
        <div className="mt-3 flex flex-col gap-3.5 pb-8">
            {groups.map((group) => {
                const open = !closed.has(group.key);
                return (
                    <section key={group.key} aria-label={group.label}>
                        <div className="flex h-8 items-center gap-1">
                            <button
                                type="button"
                                aria-expanded={open}
                                aria-label={`${open ? 'Collapse' : 'Expand'} ${group.label}`}
                                onClick={() => toggle(group.key)}
                                className="grid size-6 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text pointer-coarse:size-11"
                            >
                                <Icon
                                    name="chevron-right"
                                    size={14}
                                    className={cx('transition-transform duration-100', open && 'rotate-90')}
                                />
                            </button>
                            <h2 className="text-ui font-semibold">{group.label}</h2>
                            <span className="ml-1 text-ui tabular-nums text-secondary">{group.tasks.length}</span>
                        </div>
                        {open ? (
                            <div className="flex flex-col">
                                <ul className="flex flex-col">
                                    {group.tasks.map((task) => (
                                        <Row key={task.id} task={task} onOpen={onOpen} onToggle={onToggle} />
                                    ))}
                                </ul>
                                {group.key === 'done' ? null : (
                                    <button
                                        type="button"
                                        onClick={() => onAdd(group)}
                                        className="flex h-[34px] w-full items-center gap-2 rounded-row px-2 text-left text-ui text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:min-h-11"
                                    >
                                        <Icon name="plus" size={16} />
                                        New
                                    </button>
                                )}
                            </div>
                        ) : null}
                    </section>
                );
            })}
        </div>
    );
}
