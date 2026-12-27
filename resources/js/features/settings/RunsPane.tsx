import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { TextField } from '@/components/ui/TextField';
import { settledFocus, useStatus } from '@/features/agent/status';
import { billingWall, useAsksForKeys, useNeedsPro } from '@/features/billing/access';
import { NeedsPro, PlanNotice } from '@/features/billing/NeedsPro';
import { isPower, isRoutine, runsApi } from '@/features/runs/api';
import { isReady } from '@/features/runs/state';
import { isRecord, send } from '@/lib/http';
import type { Power, RunsState, Routine, SharedProps } from '@/types';
import type { SettingsSection } from './SettingsDialog';

type Powers = RunsState['powers'];

const isPowers = (value: unknown): value is Powers =>
    Array.isArray(value) &&
    value.every((power) => isRecord(power) && isPower(power.id) && typeof power.ready === 'boolean');

const KEY_POWERS: readonly { id: Power; name: string; note: string }[] = [
    { id: 'claude', name: 'Claude key', note: 'Runs on the Anthropic API and is paid from your Anthropic account' },
    { id: 'openai', name: 'OpenAI key', note: 'Runs on the OpenAI API and is paid from your OpenAI account' },
];

const ROW = 'grid gap-2 border-b border-hairline py-4 sm:grid-cols-[180px_minmax(0,1fr)] sm:gap-4';
const FOCUSABLE = 'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text';

/** The settings page as data, for the dialog that sits over another page: the routines, and the powers as they are now. */
async function loadRunSettings(
    version: string | null,
): Promise<{ ok: true; routines: Routine[]; powers: Powers | null } | { ok: false; message: string }> {
    const headers: Record<string, string> = { 'X-Inertia': 'true' };
    if (version !== null) headers['X-Inertia-Version'] = version;
    const result = await send('GET', '/settings/runs', undefined, { headers });
    if (!result.ok) return { ok: false, message: result.message };
    const props = isRecord(result.value) && isRecord(result.value.props) ? result.value.props : null;
    const settings = props !== null && isRecord(props.runSettings) ? props.runSettings : null;
    const routines = settings?.routines;
    if (!Array.isArray(routines) || !routines.every(isRoutine)) {
        return { ok: false, message: 'Something went wrong. Please try again.' };
    }
    const shared = props !== null && isRecord(props.runs) ? props.runs.powers : null;
    return { ok: true, routines, powers: isPowers(shared) ? shared : null };
}

/** Brings the shared prop `runs` in line with what was just saved or removed, without a reload. */
function shareRoutines(routines: Routine[]) {
    router.replaceProp('runs', (old: unknown) =>
        isRecord(old) ? { ...old, routines: routines.map(({ id, name }) => ({ id, name })) } : old,
    );
}

function RoutineRow({
    routine,
    onRemoved,
    say,
}: {
    routine: Routine;
    onRemoved: (id: string) => void;
    say: (text: string) => void;
}) {
    const [asking, setAsking] = useState(false);
    const [removing, setRemoving] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const row = useRef<HTMLLIElement>(null);
    const question = useRef<HTMLDivElement>(null);

    function ask(event: MouseEvent<HTMLElement>) {
        setAsking(true);
        settledFocus(
            event.currentTarget,
            () => question.current,
            () => '',
            say,
        );
    }

    function keep(event: MouseEvent<HTMLElement>) {
        setAsking(false);
        settledFocus(
            event.currentTarget,
            () => row.current,
            () => '',
            say,
        );
    }

    async function remove() {
        setRemoving(true);
        setError(null);
        const result = await runsApi.removeRoutine(routine.id);
        setRemoving(false);
        if (result.ok) onRemoved(routine.id);
        else setError(result.message);
    }

    return (
        <li ref={row} tabIndex={-1} className={`flex flex-col gap-2 border-b border-hairline py-3 ${FOCUSABLE}`}>
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
                <div className="min-w-0 flex-1">
                    <div className="truncate text-ui font-medium">{routine.name}</div>
                    <div className="truncate text-small text-secondary">
                        <span className="sr-only">{`Routine id ${routine.routineId}. Token ends in ${routine.lastFour}.`}</span>
                        <span aria-hidden="true">
                            {routine.routineId} · token ends {routine.lastFour}
                        </span>
                    </div>
                </div>
                {asking ? null : (
                    <Button variant="text" aria-label={`Remove ${routine.name}`} onClick={ask}>
                        Remove
                    </Button>
                )}
            </div>
            {asking ? (
                <div
                    ref={question}
                    tabIndex={-1}
                    role="group"
                    aria-label={`Remove ${routine.name}?`}
                    className={`flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3 ${FOCUSABLE}`}
                >
                    <p className="flex-1 text-ui">
                        Remove this routine? Plans that use it cannot start until you pick another.
                    </p>
                    <div className="flex gap-2">
                        <Button loading={removing} onClick={() => void remove()}>
                            Remove routine
                        </Button>
                        <Button variant="text" disabled={removing} onClick={keep}>
                            Keep it
                        </Button>
                    </div>
                </div>
            ) : null}
            {error === null ? null : (
                <p role="alert" className="text-small text-danger">
                    {error}
                </p>
            )}
        </li>
    );
}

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
    const [name, setName] = useState('');
    const [routineId, setRoutineId] = useState('');
    const [token, setToken] = useState('');
    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});
    const [general, setGeneral] = useState<{ message: string; code: string | null } | null>(null);
    const [said, say] = useStatus();
    const form = useRef<HTMLFormElement>(null);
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

    async function save() {
        if (saving) return;
        setSaving(true);
        setErrors({});
        setGeneral(null);
        const result = await runsApi.saveRoutine({
            name: name.trim(),
            routineId: routineId.trim(),
            token: token.trim(),
        });
        setSaving(false);
        if (!result.ok) {
            const found = result.errors ?? {};
            const fields = {
                ...(found.name === undefined ? {} : { name: found.name }),
                ...(found.routine_id === undefined && found.routineId === undefined
                    ? {}
                    : { routineId: found.routine_id ?? found.routineId ?? '' }),
                ...(found.token === undefined ? {} : { token: found.token }),
            };
            setErrors(fields);
            if (Object.keys(fields).length === 0) setGeneral(result);
            // The first field that was refused takes the focus; the token stays as it was typed.
            setTimeout(() => form.current?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus(), 0);
            return;
        }
        const next = [...(routines ?? []), result.value].sort((a, b) => a.name.localeCompare(b.name));
        setRoutines(next);
        shareRoutines(next);
        setName('');
        setRoutineId('');
        setToken('');
        say(`Routine ${result.value.name} saved`);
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
    const wall = billingWall(general?.code);

    if (routines === null) {
        return (
            <div className="mt-3 border-t border-hairline pt-5 text-ui text-secondary">
                {needs}
                {failure === null ? (
                    <p role="status" className="flex items-center gap-2">
                        <Spinner />
                        Loading
                    </p>
                ) : (
                    <div className="flex flex-col items-start gap-3">
                        <p className="text-danger">{failure}</p>
                        <Button
                            onClick={() => {
                                setFailure(null);
                                setAttempt((count) => count + 1);
                            }}
                        >
                            Try again
                        </Button>
                    </div>
                )}
            </div>
        );
    }

    const ready = (id: Power) => isReady(page.props.runs, id);
    const routineList = (
        <div ref={list} tabIndex={-1} className={`mt-2 border-t border-hairline ${FOCUSABLE}`}>
            {routines.length === 0 ? (
                <p className="border-b border-hairline py-4 text-ui text-secondary">
                    {basic ? 'No routine is connected.' : 'No routine is connected yet.'}
                </p>
            ) : (
                <ul>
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
                <div className="mt-3 border-t border-hairline pt-5">{needs}</div>
                <h3 className="mt-6 text-body font-semibold">Claude routines</h3>
                {routineList}
                <div role="status" aria-live="polite" className="sr-only">
                    {said}
                </div>
            </div>
        );
    }

    return (
        <div>
            <p className="mt-3 text-ui text-secondary">
                {keys
                    ? 'Runs start on their own at the time you plan, on your own account with the provider. They can cost money.'
                    : 'Runs start on their own at the time you plan. Claude and OpenAI runs count toward your AI usage.'}
            </p>

            {keys ? (
                <>
                    <h3 className="mt-6 text-body font-semibold">What can run a task</h3>
                    <div className="mt-2 border-t border-hairline">
                        {KEY_POWERS.map(({ id, name: label, note }) => (
                            <div key={id} className={ROW}>
                                <div className="sm:pt-1.5">
                                    <div className="text-ui font-medium">{label}</div>
                                    <div className="mt-0.5 text-small text-secondary">{note}</div>
                                </div>
                                <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
                                    <span className="min-h-9 flex-1 text-ui sm:flex sm:items-center">
                                        {ready(id) ? 'Ready' : 'Needs a key first'}
                                    </span>
                                    {ready(id) ? null : (
                                        <Button
                                            aria-label={`Add the ${label} in AI models`}
                                            onClick={() => onSection('ai')}
                                        >
                                            Add it in AI models
                                        </Button>
                                    )}
                                </div>
                            </div>
                        ))}
                    </div>
                </>
            ) : null}

            <h3 className="mt-6 text-body font-semibold">Claude routines</h3>
            <p className="mt-1 text-ui text-secondary">
                A routine you made in your own Claude app starts runs on your Claude plan.
            </p>
            {routineList}

            <h4 className="mt-5 text-ui font-semibold">Connect a routine</h4>
            <ol className="mt-2 flex list-decimal flex-col gap-1 pl-5 text-ui text-secondary">
                <li>In Claude, create a routine and add an API trigger to it.</li>
                <li>Write its prompt so that it carries out the text it is sent.</li>
                <li>Copy the routine id and the token Claude shows you.</li>
                <li>Paste them here.</li>
            </ol>
            <form
                ref={form}
                noValidate
                onSubmit={(event) => {
                    event.preventDefault();
                    void save();
                }}
                className="mt-4 flex flex-col gap-3"
            >
                <TextField
                    label="Name"
                    name="routine-name"
                    autoComplete="off"
                    maxLength={80}
                    readOnly={saving}
                    value={name}
                    error={errors.name}
                    onChange={(event) => {
                        setName(event.target.value);
                        setErrors(({ name: _gone, ...rest }) => rest);
                    }}
                />
                <TextField
                    label="Routine id"
                    name="routine-id"
                    autoComplete="off"
                    autoCapitalize="off"
                    spellCheck={false}
                    readOnly={saving}
                    value={routineId}
                    hint="It starts with trig_. You can paste the whole address."
                    error={errors.routineId}
                    onChange={(event) => {
                        setRoutineId(event.target.value);
                        setErrors(({ routineId: _gone, ...rest }) => rest);
                    }}
                />
                <TextField
                    label="Token"
                    name="routine-token"
                    type="password"
                    autoComplete="new-password"
                    autoCapitalize="off"
                    spellCheck={false}
                    readOnly={saving}
                    value={token}
                    error={errors.token}
                    onChange={(event) => {
                        setToken(event.target.value);
                        setErrors(({ token: _gone, ...rest }) => rest);
                    }}
                />
                {general === null ? null : wall !== null ? (
                    <PlanNotice wall={wall} onPlan={() => onSection('plan')} />
                ) : (
                    <p role="alert" className="text-small text-danger">
                        {general.message}
                    </p>
                )}
                <div>
                    <Button
                        type="submit"
                        variant="primary"
                        loading={saving}
                        disabled={name.trim() === '' || routineId.trim() === '' || token.trim() === ''}
                    >
                        Save routine
                    </Button>
                </div>
            </form>

            <div role="status" aria-live="polite" className="sr-only">
                {said}
            </div>
            <ul className="mt-5 flex list-disc flex-col gap-1 pl-5 text-ui text-secondary">
                <li>Facedive can only check a token by starting the routine, so your first run is the check.</li>
                <li>Runs there use your own Claude plan, and Claude allows about 30 starts an hour.</li>
                <li>Facedive cannot see how such a run ends, so it shows as handed over, with a link.</li>
            </ul>
        </div>
    );
}
