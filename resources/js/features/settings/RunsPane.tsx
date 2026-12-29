import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/Button';
import { cx } from '@/components/ui/cx';
import { settledFocus, useStatus } from '@/features/agent/status';
import { useAsksForKeys, useNeedsPro } from '@/features/billing/access';
import { NeedsPro } from '@/features/billing/NeedsPro';
import { isRoutine } from '@/features/runs/api';
import { isReady } from '@/features/runs/state';
import { isRecord } from '@/lib/http';
import type { Power, Routine, SharedProps } from '@/types';
import { PaneLoading } from './PaneLoading';
import { RoutineForm } from './RoutineForm';
import { RoutineRow } from './RoutineRow';
import type { SettingsSection } from './SettingsDialog';
import { Card, Chip, FOCUS_RING, RowText, SETTING_ROW } from './kit';
import { loadRunSettings, shareRoutines } from './runSettings';

const KEY_POWERS: readonly { id: Power; name: string; note: string }[] = [
    { id: 'claude', name: 'Claude key', note: 'Runs on the Anthropic API and is paid from your Anthropic account' },
    { id: 'openai', name: 'OpenAI key', note: 'Runs on the OpenAI API and is paid from your OpenAI account' },
];

/** Settings > Agent runs, where a Basic person can only see and remove their routines. What is typed lives here only. */
export function RunsPane({ onSection }: { onSection: (section: SettingsSection) => void }) {
    const page = usePage<SharedProps>();
    const basic = useNeedsPro();
    const keys = useAsksForKeys();
    const sharedRuns = page.props.runs !== null;
    const version = page.version ?? null;
    const initial = (page.props as Record<string, unknown>).runSettings;
    const [routines, setRoutines] = useState<Routine[] | null>(() =>
        isRecord(initial) && Array.isArray(initial.routines) && initial.routines.every(isRoutine)
            ? initial.routines
            : null,
    );
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    const [said, say] = useStatus();
    const list = useRef<HTMLDivElement>(null);

    useEffect(() => {
        let current = true;
        void loadRunSettings(version).then((result) => {
            if (!current) return;
            if (!result.ok) {
                setFailure((now) => now ?? result.message);
                return;
            }
            setFailure(null);
            setRoutines(result.routines);
            shareRoutines(result.routines);
            if (result.powers !== null && sharedRuns) router.replaceProp('runs.powers', result.powers);
        });
        return () => {
            current = false;
        };
    }, [version, attempt, sharedRuns]);

    function added(routine: Routine) {
        const next = [...(routines ?? []), routine].sort((a, b) => a.name.localeCompare(b.name));
        setRoutines(next);
        shareRoutines(next);
        say(`Routine ${routine.name} saved`);
    }

    function removed(id: string) {
        const next = (routines ?? []).filter((routine) => routine.id !== id);
        setRoutines(next);
        shareRoutines(next);
        // The row that held the button is gone.
        settledFocus(
            { isConnected: false },
            () => list.current,
            () => 'Routine removed',
            say,
        );
    }

    const needs = basic ? <NeedsPro feature="runs" onSeePlan={() => onSection('plan')} /> : null;

    if (routines === null) {
        return (
            <PaneLoading
                failure={failure}
                onRetry={() => {
                    setFailure(null);
                    setAttempt((count) => count + 1);
                }}
            >
                {needs}
            </PaneLoading>
        );
    }

    const ready = (id: Power) => isReady(page.props.runs, id);
    const routineList = (
        <div ref={list} tabIndex={-1} className={cx('rounded-row', FOCUS_RING)}>
            {routines.length === 0 ? (
                <p className="py-4 text-ui text-secondary">
                    {basic ? 'No routine is connected.' : 'No routine is connected yet.'}
                </p>
            ) : (
                <ul className="divide-y divide-hairline">
                    {routines.map((routine) => (
                        <RoutineRow key={routine.id} routine={routine} onRemoved={removed} say={say} />
                    ))}
                </ul>
            )}
        </div>
    );

    if (basic) {
        return (
            <div>
                <Card>
                    <div className="py-4">{needs}</div>
                </Card>
                <Card title="Claude routines">{routineList}</Card>
                <div role="status" aria-live="polite" className="sr-only">
                    {said}
                </div>
            </div>
        );
    }

    return (
        <div>
            <p className="mt-4 text-ui text-secondary">
                {keys
                    ? 'Runs start on their own at the time you plan, on your own account with the provider. They can cost money.'
                    : 'Runs start on their own at the time you plan. Claude and OpenAI runs count toward your AI usage.'}
            </p>

            {keys ? (
                <Card title="What can run a task">
                    {KEY_POWERS.map(({ id, name, note }) => (
                        <div key={id} className={SETTING_ROW}>
                            <RowText label={name} help={note} />
                            <div className="flex flex-col items-start gap-2 sm:flex-row sm:items-center sm:justify-end sm:gap-3">
                                <Chip tone={ready(id) ? 'good' : 'attention'}>
                                    {ready(id) ? 'Ready' : 'Needs a key first'}
                                </Chip>
                                {ready(id) ? null : (
                                    <Button aria-label={`Add the ${name} in AI models`} onClick={() => onSection('ai')}>
                                        Add it in AI models
                                    </Button>
                                )}
                            </div>
                        </div>
                    ))}
                </Card>
            ) : null}

            <Card
                title="Claude routines"
                note="A routine you made in your own Claude app starts runs on your Claude plan."
            >
                {routineList}
            </Card>

            <RoutineForm onSaved={added} onPlan={() => onSection('plan')} />

            <div role="status" aria-live="polite" className="sr-only">
                {said}
            </div>
            <ul className="mt-4 flex list-disc flex-col gap-1 pl-5 text-small text-secondary">
                <li>Facedive can only check a token by starting the routine, so your first run is the check.</li>
                <li>Runs there use your own Claude plan, and Claude allows about 30 starts an hour.</li>
                <li>Facedive cannot see how such a run ends, so it shows as handed over, with a link.</li>
            </ul>
        </div>
    );
}
