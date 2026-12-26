// The side panel for runs: the form for a new run, or an open run with its result and buttons.

import { usePage } from '@inertiajs/react';
import { useState } from 'react';
import { PanelShell } from '../calendar/ItemPanel';
import { isValidTimeZone } from '../calendar/zone';
import { RunForm } from './RunForm';
import { RunView } from './RunView';
import { runKey } from './state';
import { closeRun, useNewRun, useOpenRun } from './store';
import type { Run, RunPlan, SharedProps } from '@/types';

/** An open run: its view, which turns into the form when the person edits it. */
function OpenRun({ run, timeZone }: { run: Run; timeZone: string }) {
    const [editing, setEditing] = useState<RunPlan | null>(null);

    if (editing !== null) {
        return (
            <>
                {run.state === 'planned' ? null : (
                    <p role="status" className="px-4 pt-4 text-ui text-secondary sm:px-8">
                        This run has started and keeps what it was.
                        {editing.repeats === 'never' ? '' : ' What you change here holds for the later ones.'}
                    </p>
                )}
                <RunForm
                    target={{ mode: 'edit', plan: editing }}
                    seed={{ date: editing.firstOn, minute: editing.startMinute }}
                    timeZone={timeZone}
                    onSaved={closeRun}
                />
            </>
        );
    }
    return <RunView run={run} timeZone={timeZone} onEdit={setEditing} />;
}

export default function RunPanel() {
    const open = useOpenRun();
    const fresh = useNewRun();
    const zone = usePage<SharedProps>().props.user?.timezone ?? 'UTC';
    const timeZone = isValidTimeZone(zone) ? zone : 'UTC';

    if (fresh !== null) {
        return (
            <PanelShell key="new" label="New run" onClose={closeRun}>
                <RunForm
                    target={{ mode: 'create' }}
                    seed={{ date: fresh.date, minute: fresh.minute }}
                    timeZone={timeZone}
                    onSaved={closeRun}
                />
            </PanelShell>
        );
    }
    if (open === null) return null;
    return (
        <PanelShell key={runKey(open)} label="Run" onClose={closeRun}>
            <OpenRun run={open} timeZone={timeZone} />
        </PanelShell>
    );
}
