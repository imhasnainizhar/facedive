// The side panel for runs: the form for a new run, or an open run with its result and buttons.

import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Icon } from '@/components/ui';
import { ITEM_PANEL_FLAG, isComposing } from '../calendar/ItemPanel';
import { isValidTimeZone } from '../calendar/zone';
import { RunForm } from './RunForm';
import { RunView } from './RunView';
import { closeRun, useNewRun, useOpenRun } from './store';
import type { Run, RunPlan, SharedProps } from '@/types';

function Shell({ label, children }: { label: string; children: ReactNode }) {
    /** What had the focus before the panel; it gets it back. */
    const opener = useRef<HTMLElement>(null);
    const panel = useRef<HTMLDivElement>(null);

    // The panel is not modal: Tab may leave it, and the page behind stays usable.
    useEffect(() => {
        if (opener.current === null && document.activeElement instanceof HTMLElement) {
            opener.current = document.activeElement;
        }
        // A form puts the focus on its own title; a view has nothing to type in, so the panel takes it.
        if (!panel.current?.contains(document.activeElement)) panel.current?.focus();
        return () => {
            // The focus went with the panel. When it is already on something else, it stays there.
            if (document.activeElement === document.body) opener.current?.focus();
        };
    }, []);
    useEffect(() => {
        function onKeyDown(event: KeyboardEvent) {
            if (event.key !== 'Escape' || event.defaultPrevented || isComposing(event)) return;
            // A dialog or a list over the panel closes first.
            if (document.querySelector('[aria-modal="true"]') !== null) return;
            opener.current?.focus();
            closeRun();
        }

        document.addEventListener('keydown', onKeyDown);
        return () => document.removeEventListener('keydown', onKeyDown);
    }, []);
    useEffect(() => {
        document.documentElement.dataset[ITEM_PANEL_FLAG] = 'open';
        return () => {
            delete document.documentElement.dataset[ITEM_PANEL_FLAG];
        };
    }, []);

    return (
        <div
            ref={panel}
            role="dialog"
            aria-label={label}
            tabIndex={-1}
            className="fixed inset-y-0 right-0 z-30 flex w-full flex-col overflow-y-auto bg-popover shadow-float outline-none sm:w-[420px]"
        >
            <div className="flex h-11 shrink-0 items-center gap-1 pl-2.5 pr-2 pointer-coarse:h-14">
                <button
                    type="button"
                    aria-label="Close"
                    onClick={() => {
                        opener.current?.focus();
                        closeRun();
                    }}
                    className="grid size-7 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:size-11"
                >
                    <Icon name="x" size={18} />
                </button>
                <span className="flex-1 pl-1.5 text-ui text-secondary">{label}</span>
            </div>
            {children}
        </div>
    );
}

/** An open run: its view, which turns into the form when the person edits it. */
function OpenRun({ run, timeZone }: { run: Run; timeZone: string }) {
    const [editing, setEditing] = useState<RunPlan | null>(null);

    if (editing !== null) {
        return (
            <RunForm
                target={{ mode: 'edit', plan: editing }}
                seed={{ date: editing.firstOn, minute: editing.startMinute }}
                timeZone={timeZone}
                onSaved={closeRun}
            />
        );
    }
    return <RunView run={run} timeZone={timeZone} onEdit={setEditing} />;
}

/** Which run is open, to tell one from the next. */
const identityOf = (run: Run): string => run.id ?? `${run.planId}@${run.slotOn ?? ''}`;

export default function RunPanel() {
    const open = useOpenRun();
    const fresh = useNewRun();
    const zone = usePage<SharedProps>().props.user?.timezone ?? 'UTC';
    const timeZone = isValidTimeZone(zone) ? zone : 'UTC';

    if (fresh !== null) {
        return (
            <Shell key="new" label="New run">
                <RunForm
                    target={{ mode: 'create' }}
                    seed={{ date: fresh.date, minute: fresh.minute }}
                    timeZone={timeZone}
                    onSaved={closeRun}
                />
            </Shell>
        );
    }
    if (open === null) return null;
    return (
        <Shell key={identityOf(open)} label="Run">
            <OpenRun key={identityOf(open)} run={open} timeZone={timeZone} />
        </Shell>
    );
}
