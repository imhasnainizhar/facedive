import { Fragment, useState } from 'react';
import { Button, Icon, cx } from '@/components/ui';
import { RunMark } from '@/features/runs/RunBlock';
import { runWord } from '@/features/runs/state';
import { TaskCheckbox } from './Checkbox';
import { clock, durationLabel, shortDate } from './dates';
import type { GroupKey, ReportedRow, RunRow, TaskGroup } from './groups';
import { REPORTED_KIND, runKey } from './kinds';
import { TagChip } from './tints';
import type { Reported, Run, Task } from '@/types';

type Props = {
    groups: readonly TaskGroup[];
    /** The runs of the days on screen; null where runs are not offered. */
    runs: readonly RunRow[] | null;
    onOpenRun: (run: Run) => void;
    reported: readonly ReportedRow[];
    onOpenReported: (schedule: Reported) => void;
    onOpen: (task: Task) => void;
    onToggle: (id: string) => void;
    onAdd: (group: TaskGroup) => void;
    /** Null when every done task is here. */
    onMoreDone: (() => void) | null;
    loadingDone: boolean;
};

function Row({ task, onOpen, onToggle }: { task: Task } & Pick<Props, 'onOpen' | 'onToggle'>) {
    const done = task.status === 'done';
    const day = task.dueOn === null ? '' : shortDate(task.dueOn);
    const time = task.dueOn === null || task.startMinute === null ? '' : clock(task.startMinute);
    const length = time === '' || task.durationMinutes === null ? '' : durationLabel(task.durationMinutes);
    const tag = task.tag === null ? null : <TagChip tag={task.tag} />;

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
                className="flex min-h-[34px] min-w-0 flex-1 rounded-row py-1 pl-1 pr-2 text-left text-ui focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text @max-xl:flex-col @max-xl:justify-center @max-xl:gap-0.5 @xl:items-center @xl:gap-2 pointer-coarse:min-h-11"
            >
                <span
                    title={task.title}
                    className={cx(
                        'line-clamp-2 min-w-0 wrap-anywhere @xl:flex-1',
                        done ? 'text-secondary line-through' : 'text-text',
                    )}
                >
                    {task.title}
                </span>
                {day === '' && task.tag === null ? null : (
                    <span className="flex flex-wrap items-center gap-x-2.5 text-small tabular-nums text-secondary @xl:hidden">
                        {[day, time, length].map((text) => (text === '' ? null : <span key={text}>{text}</span>))}
                        {tag}
                    </span>
                )}
                <span className="hidden w-24 shrink-0 whitespace-nowrap tabular-nums text-secondary @xl:block">
                    {day}
                </span>
                <span className="hidden w-12 shrink-0 tabular-nums text-secondary @xl:block">{time}</span>
                <span className="hidden w-[84px] shrink-0 whitespace-nowrap tabular-nums text-secondary @xl:block">
                    {length}
                </span>
                <span className="hidden w-24 shrink-0 @xl:block">{tag}</span>
            </button>
        </li>
    );
}

function ReportedListRow({
    row: { schedule, date, minute },
    onOpen,
}: {
    row: ReportedRow;
    onOpen: Props['onOpenReported'];
}) {
    return (
        <li className="flex items-center rounded-row pl-1 hover:bg-hover">
            <button
                type="button"
                onClick={() => onOpen(schedule)}
                className="flex min-h-[34px] min-w-0 flex-1 rounded-row py-1 pl-2 pr-2 text-left text-ui focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text @max-xl:flex-col @max-xl:justify-center @max-xl:gap-0.5 @xl:items-center @xl:gap-2 pointer-coarse:min-h-11"
            >
                <span className="flex min-w-0 items-center gap-2 @xl:flex-1">
                    <Icon name={REPORTED_KIND.icon} size={14} className="shrink-0 text-text/80" />
                    <span className="min-w-0 wrap-anywhere text-text">{REPORTED_KIND.words(schedule)}</span>
                </span>
                <span className="flex gap-2.5 text-small tabular-nums text-secondary @xl:text-ui">
                    <span className="@xl:w-24">{shortDate(date)}</span>
                    <span className="@xl:w-12">{clock(minute)}</span>
                </span>
            </button>
        </li>
    );
}

const RUNS = 'runs';
const REPORTED = 'reported';
type Key = GroupKey | typeof RUNS | typeof REPORTED;

function GroupHead({
    label,
    count,
    open,
    onToggle,
}: {
    label: string;
    count: number;
    open: boolean;
    onToggle: () => void;
}) {
    return (
        <div className="flex h-8 items-center gap-1">
            <button
                type="button"
                aria-expanded={open}
                aria-label={`${open ? 'Collapse' : 'Expand'} ${label}`}
                onClick={onToggle}
                className="grid size-6 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent-text pointer-coarse:size-11"
            >
                <Icon
                    name="chevron-right"
                    size={14}
                    className={cx('transition-transform duration-100', open && 'rotate-90')}
                />
            </button>
            <h2 className="text-ui font-semibold">{label}</h2>
            <span className="ml-1 text-ui tabular-nums text-secondary">{count}</span>
        </div>
    );
}

function RunListRow({ row: { run, date, minute }, onOpen }: { row: RunRow; onOpen: Props['onOpenRun'] }) {
    const word = runWord(run);
    return (
        <li className="flex items-center rounded-row pl-1 hover:bg-hover">
            <button
                type="button"
                onClick={() => onOpen(run)}
                className="flex min-h-[34px] min-w-0 flex-1 rounded-row py-1 pl-2 pr-2 text-left text-ui focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text @max-xl:flex-col @max-xl:justify-center @max-xl:gap-0.5 @xl:items-center @xl:gap-2 pointer-coarse:min-h-11"
            >
                <span className="flex min-w-0 items-center gap-2 @xl:flex-1">
                    <RunMark run={run} size={14} />
                    <span title={run.title} className="line-clamp-2 min-w-0 wrap-anywhere text-text">
                        {run.title}
                    </span>
                </span>
                <span className="flex flex-wrap items-center gap-x-2.5 text-small tabular-nums text-secondary @xl:hidden">
                    <span>{shortDate(date)}</span>
                    <span>{clock(minute)}</span>
                    <span>{word}</span>
                </span>
                <span className="hidden w-24 shrink-0 whitespace-nowrap tabular-nums text-secondary @xl:block">
                    {shortDate(date)}
                </span>
                <span className="hidden w-12 shrink-0 tabular-nums text-secondary @xl:block">{clock(minute)}</span>
                <span className="hidden w-28 shrink-0 whitespace-nowrap text-secondary @xl:block">{word}</span>
            </button>
        </li>
    );
}

export function ListView({
    groups,
    runs,
    onOpenRun,
    reported,
    onOpenReported,
    onOpen,
    onToggle,
    onAdd,
    onMoreDone,
    loadingDone,
}: Props) {
    const [closed, setClosed] = useState<ReadonlySet<Key>>(new Set());

    function toggle(key: Key) {
        setClosed((now) => {
            const next = new Set(now);
            if (next.has(key)) next.delete(key);
            else next.add(key);
            return next;
        });
    }

    const runsOpen = !closed.has(RUNS);
    // Beside the tasks, above the done ones, which can be long.
    const runsGroup =
        runs === null || runs.length === 0 ? null : (
            <section key={RUNS} aria-label="Runs">
                <GroupHead label="Runs" count={runs.length} open={runsOpen} onToggle={() => toggle(RUNS)} />
                {runsOpen ? (
                    <ul className="flex flex-col">
                        {runs.map((row) => (
                            <RunListRow key={runKey(row.run)} row={row} onOpen={onOpenRun} />
                        ))}
                    </ul>
                ) : null}
            </section>
        );

    const reportedOpen = !closed.has(REPORTED);
    const reportedGroup =
        reported.length === 0 ? null : (
            <section key={REPORTED} aria-label="Reported by your apps">
                <GroupHead
                    label="Reported by your apps"
                    count={reported.length}
                    open={reportedOpen}
                    onToggle={() => toggle(REPORTED)}
                />
                {reportedOpen ? (
                    <ul className="flex flex-col">
                        {reported.map((row) => (
                            <ReportedListRow key={row.schedule.id} row={row} onOpen={onOpenReported} />
                        ))}
                    </ul>
                ) : null}
            </section>
        );

    return (
        <div className="@container mt-3 flex flex-col gap-3.5 pb-8">
            {groups.map((group) => {
                const open = !closed.has(group.key);
                return (
                    <Fragment key={group.key}>
                        {group.key === 'done' ? runsGroup : null}
                        {group.key === 'done' ? reportedGroup : null}
                        <section aria-label={group.label}>
                            <GroupHead
                                label={group.label}
                                count={group.tasks.length}
                                open={open}
                                onToggle={() => toggle(group.key)}
                            />
                            {open ? (
                                <div className="flex flex-col">
                                    <ul className="flex flex-col">
                                        {group.tasks.map((task) => (
                                            <Row key={task.id} task={task} onOpen={onOpen} onToggle={onToggle} />
                                        ))}
                                    </ul>
                                    {group.key === 'done' ? (
                                        onMoreDone === null ? null : (
                                            <div className="pl-1 pt-1">
                                                <Button variant="text" loading={loadingDone} onClick={onMoreDone}>
                                                    Show more
                                                </Button>
                                            </div>
                                        )
                                    ) : (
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
                    </Fragment>
                );
            })}
            {groups.some(({ key }) => key === 'done') ? null : runsGroup}
            {groups.some(({ key }) => key === 'done') ? null : reportedGroup}
        </div>
    );
}
