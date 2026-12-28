import { Icon } from '@/components/ui/Icon';
import { RunMark } from '@/features/runs/RunBlock';
import { RUN_STATE } from '@/features/runs/state';
import type { RunState } from '@/types';

type Arrive = { at: number; from?: string };

const arrive = ({ at, from = '0,12' }: Arrive) => ({ 'data-motion': true, 'data-at': at, 'data-from': from });

export function Card({ title, children, ...when }: Arrive & { title: string; children: React.ReactNode }) {
    return (
        <div {...arrive(when)} className="min-w-0 rounded-card bg-popover p-3">
            <p className="px-2 pb-2 pt-1 text-ui text-secondary">{title}</p>
            {children}
        </div>
    );
}

export function TaskRow({ title, when, ...come }: Arrive & { title: string; when: string }) {
    return (
        <div {...arrive(come)} className="flex min-h-12 min-w-0 items-center gap-3 rounded-row px-2 text-body">
            <span className="size-4 flex-none rounded-check shadow-[inset_0_0_0_1.5px_rgb(255_255_255/0.65)]" />
            <span className="min-w-0 truncate font-medium">{title}</span>
            <span className="ml-auto flex-none rounded-tag bg-tint-grey px-2 py-1 text-ui font-medium tabular-nums">
                {when}
            </span>
        </div>
    );
}

const STEPS: readonly { state: RunState; on: number; off: number }[] = [
    { state: 'planned', on: 0, off: 0.3 },
    { state: 'running', on: 0.3, off: 0.65 },
    { state: 'done', on: 0.65, off: 2 },
];

export function Run({ title, time }: { title: string; time: string }) {
    return (
        <span className="grid">
            {STEPS.map(({ state, on, off }) => (
                <span
                    key={state}
                    data-motion
                    data-on={on}
                    data-off={off}
                    aria-hidden={state === 'done' ? undefined : true}
                    className={`col-start-1 row-start-1 flex min-h-14 min-w-0 items-center gap-3 rounded-row bg-tint-grey px-3 py-2 ${state === 'done' ? '' : 'opacity-0'}`}
                >
                    <RunMark run={{ state, power: 'own_app', stopping: false }} />
                    <span className="min-w-0">
                        <span className="block truncate text-body font-medium">{title}</span>
                        <span className="block text-ui text-secondary tabular-nums">
                            {time} · {RUN_STATE[state].word}
                        </span>
                    </span>
                </span>
            ))}
        </span>
    );
}

export function Change({ title, detail, ...when }: Arrive & { title: string; detail: string }) {
    return (
        <div {...arrive(when)} className="min-w-0 rounded-card bg-popover p-3">
            <div className="flex items-center gap-2.5 rounded-row bg-hover px-3 py-3">
                <Icon name="calendar" size={16} className="flex-none text-secondary" />
                <div className="min-w-0 flex-1">
                    <p className="break-words text-body font-medium">{title}</p>
                    <p className="break-words text-ui text-secondary">Added · {detail}</p>
                </div>
                <span className="flex flex-none items-center gap-1.5 text-ui font-medium text-secondary">
                    <Icon name="undo" size={14} />
                    Undo
                </span>
            </div>
        </div>
    );
}
