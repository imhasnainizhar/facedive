// The page header of the calendar and the list. It folds by its own width: the agent's panel narrows it, not the window.

import { useSyncExternalStore } from 'react';
import type { KeyboardEvent, ReactNode } from 'react';
import { Button, Icon, Menu, cx } from '@/components/ui';
import { agentOf } from '@/features/agent/store';
import { PlanWeekButton } from '@/features/suggestions/PlanWeekButton';

export type CalendarMode = 'calendar' | 'list';

const MODES = [
    { id: 'calendar', label: 'Calendar', icon: 'calendar' },
    { id: 'list', label: 'List', icon: 'list' },
] as const;

const PAGE_NAMES: Record<CalendarMode, string> = { calendar: 'Calendar', list: 'Tasks' };

const FOCUS = 'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text';

/** `compact` shows icons only, at a phone's hit size. */
export function ViewSwitch({
    view,
    onView,
    compact = false,
}: {
    view: CalendarMode;
    onView: (view: CalendarMode) => void;
    compact?: boolean;
}) {
    function onKey(event: KeyboardEvent) {
        if (!['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(event.key)) return;
        event.preventDefault();
        const other = view === 'calendar' ? 'list' : 'calendar';
        const next = event.key === 'Home' ? 'calendar' : event.key === 'End' ? 'list' : other;
        event.currentTarget.parentElement?.querySelector<HTMLElement>(`#tab-${next}`)?.focus();
        if (next !== view) onView(next);
    }

    return (
        <div
            role="tablist"
            aria-label="View"
            className="flex shrink-0 gap-0.5 rounded-button bg-white/[.04] p-0.5 ring-1 ring-inset ring-hairline"
        >
            {MODES.map(({ id, label, icon }) => (
                <button
                    key={id}
                    type="button"
                    role="tab"
                    id={`tab-${id}`}
                    aria-selected={view === id}
                    aria-controls="calendar-view"
                    tabIndex={view === id ? 0 : -1}
                    title={compact ? label : undefined}
                    onClick={() => onView(id)}
                    onKeyDown={onKey}
                    className={cx(
                        'flex items-center justify-center rounded-row text-ui font-medium hover:text-text focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text pointer-coarse:h-11',
                        compact ? 'h-9 w-10 pointer-coarse:w-11' : 'h-7 px-3',
                        view === id ? 'bg-selected text-text shadow-raised' : 'text-secondary',
                    )}
                >
                    {compact ? (
                        <>
                            <Icon name={icon} size={16} />
                            <span className="sr-only">{label}</span>
                        </>
                    ) : (
                        label
                    )}
                </button>
            ))}
        </div>
    );
}

function Arrow({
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
            className={cx(
                'grid size-8 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text pointer-coarse:size-11',
                FOCUS,
            )}
        >
            <Icon name={icon} size={16} />
        </button>
    );
}

export function WeekButtons({ onToday, onMove }: { onToday: () => void; onMove: (days: -7 | 7) => void }) {
    return (
        <div className="flex shrink-0 items-center">
            <Button variant="text" className="px-2! max-md:px-1.5!" onClick={onToday}>
                Today
            </Button>
            <Arrow label="Previous week" icon="chevron-left" onClick={() => onMove(-7)} />
            <Arrow label="Next week" icon="chevron-right" onClick={() => onMove(7)} />
        </div>
    );
}

/** The one main button; a menu where there is more than a task to add. */
export function NewButton({ onTask, onRun }: { onTask: () => void; onRun: (() => void) | null }) {
    if (onRun === null) {
        return (
            <Button variant="primary" onClick={onTask}>
                <Icon name="plus" size={14} strokeWidth={2.4} />
                New
            </Button>
        );
    }

    return (
        <Menu
            label="New"
            align="end"
            triggerClassName="bg-accent-fill! px-3! text-accent-on! hover:bg-accent-fill! hover:brightness-95 active:bg-accent-fill! active:brightness-90 aria-expanded:bg-accent-fill!"
            trigger={
                <>
                    <Icon name="plus" size={14} strokeWidth={2.4} />
                    New
                    <Icon name="chevron-down" size={14} />
                </>
            }
            items={[
                { label: 'Task', icon: 'check-square', onSelect: onTask },
                { label: 'Agent run', icon: 'cpu', onSelect: onRun },
            ]}
        />
    );
}

/** Where there is no room for the quiet action's button. */
function QuietMenu({ owner, onPlan }: { owner: string; onPlan: () => void }) {
    const store = agentOf(owner);
    const sending = useSyncExternalStore(
        store.subscribe,
        () => store.read().sending,
        () => false,
    );

    return (
        <Menu
            label="More actions"
            align="end"
            triggerClassName="w-8 justify-center px-0! text-secondary! pointer-coarse:w-11"
            trigger={<Icon name="more" size={18} strokeWidth={2.4} />}
            items={[
                {
                    label: sending ? 'Planning your week' : 'Plan my week',
                    icon: 'sparkles',
                    onSelect: onPlan,
                    disabled: sending,
                },
            ]}
        />
    );
}

type Props = {
    view: CalendarMode;
    /** The one short line under the page's name. */
    line: string;
    /** Today and the arrows; null in the list. */
    weekButtons: ReactNode;
    /** Plan my week; null where it is not offered. */
    plan: { owner: string; onPlan: () => void } | null;
    newButton: ReactNode;
    onView: (view: CalendarMode) => void;
};

export function CalendarHeader({ view, line, weekButtons, plan, newButton, onView }: Props) {
    return (
        <div className="flex flex-wrap items-center gap-x-2 gap-y-2 py-2.5">
            <div className="mr-auto min-w-0">
                <h1 className="truncate text-heading">{PAGE_NAMES[view]}</h1>
                <p className="truncate text-small tabular-nums text-secondary">{line}</p>
            </div>
            <div className="flex items-center gap-2 @max-2xl:order-last @max-2xl:basis-full @max-2xl:justify-between">
                <ViewSwitch view={view} onView={onView} />
                {weekButtons}
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
                {plan === null ? null : (
                    <>
                        <div className="flex @max-2xl:hidden">
                            <PlanWeekButton {...plan} />
                        </div>
                        <div className="@2xl:hidden">
                            <QuietMenu {...plan} />
                        </div>
                    </>
                )}
                {newButton}
            </div>
        </div>
    );
}

/** A phone's first row, beside the menu button. */
export function PhoneHeader({ view, plan, newButton }: Pick<Props, 'view' | 'plan' | 'newButton'>) {
    return (
        <div className="flex items-center gap-1.5">
            <h1 className="mr-auto min-w-0 truncate text-heading">{PAGE_NAMES[view]}</h1>
            {plan === null ? null : <QuietMenu {...plan} />}
            {newButton}
        </div>
    );
}

/** A phone's second row: the dates on one line, the arrows and the view switch. */
export function PhoneNav({ view, line, weekButtons, onView }: Pick<Props, 'view' | 'line' | 'weekButtons' | 'onView'>) {
    return (
        <div className="flex items-center gap-1 border-b border-hairline px-3 pb-1.5 max-[374px]:px-1.5">
            <span className="mr-auto min-w-0 truncate text-ui tabular-nums text-secondary">{line}</span>
            {weekButtons}
            <ViewSwitch view={view} onView={onView} compact />
        </div>
    );
}
