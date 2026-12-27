// Settings > Memory: what Facedive remembers, and the person's say over it (BH-MEM-11, BH-MEM-15, BR-MEM-02).

import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { MouseEvent, ReactNode } from 'react';
import { Button } from '@/components/ui/Button';
import { Select } from '@/components/ui/Select';
import { Spinner } from '@/components/ui/Spinner';
import { Switch } from '@/components/ui/Switch';
import { TextField } from '@/components/ui/TextField';
import { agentOf } from '@/features/agent/store';
import { settledFocus, useStatus } from '@/features/agent/status';
import { isValidTimeZone, wallAt } from '@/features/calendar/zone';
import { GONE, memoryApi } from '@/features/memory/api';
import type { MemoryInput } from '@/features/memory/api';
import { loadMemorySettings, parseMemorySettings } from '@/features/memory/settings';
import { sameSession, sessionNow } from '@/features/runs/session';
import type { FieldErrors, Outcome } from '@/lib/http';
import type { Memory, MemoryKind, MemorySettingsProps, SharedProps } from '@/types';

/** The most a person can have; one more makes the oldest episode go (BR-MEM-10). */
const MOST_MEMORIES = 200;
const GROUP = 'mt-2 border-t border-hairline';
const ROW = 'border-b border-hairline py-3';
const NOTE = 'mt-1 text-ui text-secondary';

const dayFormat = (timeZone: string) =>
    new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric', timeZone });

function origin(memory: Memory, timeZone: string): string {
    const from = memory.source === 'chat' ? 'From a chat' : 'Added or edited by you';
    const when = dayFormat(timeZone).format(new Date(memory.updatedAt));
    const happened =
        memory.happenedOn === null ? '' : `Happens on ${dayFormat('UTC').format(new Date(memory.happenedOn))} · `;
    return `${happened}${from}, ${when}`;
}

type FormProps = {
    initial: { kind: MemoryKind; text: string; happenedOn: string };
    submitLabel: string;
    /** Sends what was typed; returns the sentences for the fields when it was refused. */
    onSave: (memory: MemoryInput) => Promise<FieldErrors | null>;
    onCancel: () => void;
};

function MemoryForm({ initial, submitLabel, onSave, onCancel }: FormProps) {
    const [values, setValues] = useState(initial);
    const [errors, setErrors] = useState<FieldErrors>({});
    const [saving, setSaving] = useState(false);
    const episode = values.kind === 'episode';
    const complete = values.text.trim() !== '' && (!episode || values.happenedOn !== '');

    async function save() {
        if (!complete || saving) return;
        setSaving(true);
        setErrors({});
        const refused = await onSave({
            kind: values.kind,
            text: values.text.trim(),
            ...(episode ? { happenedOn: values.happenedOn } : {}),
        });
        setSaving(false);
        if (refused !== null) setErrors(refused);
    }

    return (
        <form
            noValidate
            onSubmit={(event) => {
                event.preventDefault();
                void save();
            }}
            className="flex flex-col gap-3 py-3"
        >
            <Select
                label="Kind"
                value={values.kind}
                options={[
                    { value: 'preference', label: 'Preference: something that lasts' },
                    { value: 'episode', label: 'Episode: something on one day' },
                ]}
                error={errors.kind}
                onChange={(event) =>
                    setValues({ ...values, kind: event.target.value === 'episode' ? 'episode' : 'preference' })
                }
            />
            <TextField
                label="What to remember"
                autoComplete="off"
                autoFocus
                maxLength={300}
                readOnly={saving}
                value={values.text}
                error={errors.text}
                onChange={(event) => setValues({ ...values, text: event.target.value })}
            />
            {episode ? (
                <TextField
                    label="Day"
                    type="date"
                    readOnly={saving}
                    value={values.happenedOn}
                    error={errors.happenedOn}
                    onChange={(event) => setValues({ ...values, happenedOn: event.target.value })}
                />
            ) : null}
            {errors.memory === undefined ? null : (
                <p role="alert" className="text-small text-danger">
                    {errors.memory}
                </p>
            )}
            <div className="flex gap-2">
                <Button type="submit" loading={saving} disabled={!complete}>
                    {submitLabel}
                </Button>
                <Button variant="text" disabled={saving} onClick={onCancel}>
                    Cancel
                </Button>
            </div>
        </form>
    );
}

function Group({ title, empty, children }: { title: string; empty: string | null; children: ReactNode }) {
    return (
        <>
            <h3 className="mt-6 text-body font-semibold">{title}</h3>
            {empty === null ? <ul className={GROUP}>{children}</ul> : <p className={NOTE}>{empty}</p>}
        </>
    );
}

export function MemoryPane() {
    const page = usePage<SharedProps>();
    const user = page.props.user;
    const owner = user?.id ?? '';
    const zone = user?.timezone ?? 'UTC';
    const timeZone = isValidTimeZone(zone) ? zone : 'UTC';
    const version = page.version ?? null;
    const [data, setData] = useState<MemorySettingsProps | null>(() => parseMemorySettings({ props: page.props }));
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    /** The id of the memory being edited, 'new' for the form that adds one. */
    const [editing, setEditing] = useState<string | null>(null);
    const [asking, setAsking] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [said, say] = useStatus();
    const top = useRef<HTMLDivElement>(null);
    const question = useRef<HTMLDivElement>(null);
    const missing = data === null;
    const learns = data?.learns;
    const sharedLearns = page.props.agent?.learns;

    useEffect(() => {
        if (!missing) return;
        let current = true;
        void loadMemorySettings(version).then((result) => {
            if (!current) return;
            if (result.ok) setData(result.body);
            else setFailure(result.message);
        });
        return () => {
            current = false;
        };
    }, [missing, version, attempt]);

    // The note that the app is in use goes by the shared prop.
    useEffect(() => {
        if (learns !== undefined && learns !== sharedLearns) router.replaceProp('agent.learns', learns);
    }, [learns, sharedLearns]);

    const update = (next: (now: MemorySettingsProps) => MemorySettingsProps) =>
        setData((now) => (now === null ? now : next(now)));
    const without = (id: string) =>
        update((now) => ({ ...now, memories: now.memories.filter((memory) => memory.id !== id) }));

    /** An answer that comes after the person signed out is nobody's. */
    async function answer<T>(sending: Promise<Outcome<T>>): Promise<Outcome<T> | null> {
        const session = sessionNow();
        const result = await sending;
        return sameSession(session) ? result : null;
    }

    function focusAfter(pressed: HTMLElement, text: string) {
        settledFocus(
            pressed,
            () => top.current,
            () => text,
            say,
        );
    }

    async function save(id: string | null, input: MemoryInput): Promise<FieldErrors | null> {
        const result = await answer(id === null ? memoryApi.addMemory(input) : memoryApi.editMemory(id, input));
        if (result === null) return null;
        if (!result.ok) {
            if (result.code === GONE && id !== null) {
                without(id);
                setEditing(null);
                setProblem(result.message);
                return null;
            }
            return result.errors ?? { memory: result.message };
        }
        const memory = result.value;
        setProblem(null);
        setEditing(null);
        // A full list dropped one to make room, and only the server knows which.
        if (id === null && (data?.memories.length ?? 0) >= MOST_MEMORIES) setData(null);
        else {
            update((now) => ({
                ...now,
                memories:
                    id === null
                        ? [memory, ...now.memories]
                        : now.memories.map((each) => (each.id === id ? memory : each)),
            }));
        }
        say(id === null ? 'Memory added' : 'Memory saved');
        return null;
    }

    async function remove(id: string, pressed: HTMLElement) {
        setBusy(id);
        setProblem(null);
        const result = await answer(memoryApi.deleteMemory(id));
        if (result === null) return;
        setBusy(null);
        if (!result.ok && result.code !== GONE) return setProblem(result.message);
        without(id);
        agentOf(owner).actions.memoryGone(id);
        focusAfter(pressed, 'Memory deleted');
    }

    async function removeAll(pressed: HTMLElement) {
        setBusy('all');
        setProblem(null);
        const result = await answer(memoryApi.deleteAll());
        if (result === null) return;
        setBusy(null);
        setAsking(false);
        if (!result.ok) return setProblem(result.message);
        setEditing(null);
        update((now) => ({ ...now, memories: [] }));
        agentOf(owner).actions.memoryGone(null);
        focusAfter(pressed, 'All memories deleted');
    }

    async function flip(which: 'learns' | 'uses', on: boolean) {
        setBusy(which);
        setProblem(null);
        const result = await answer(memoryApi.saveSwitches({ [which]: on }));
        if (result === null) return;
        setBusy(null);
        if (!result.ok) return setProblem(result.message);
        update((now) => ({ ...now, [which]: on }));
    }

    if (data === null) {
        return (
            <div className="mt-3 border-t border-hairline pt-5 text-ui text-secondary">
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

    const today = wallAt(Date.now(), timeZone).date;

    function rows(kind: MemoryKind) {
        return data?.memories
            .filter((memory) => memory.kind === kind)
            .map((memory) => (
                <li key={memory.id} className={ROW}>
                    {editing === memory.id ? (
                        <MemoryForm
                            initial={{
                                kind: memory.kind,
                                text: memory.text,
                                happenedOn: memory.happenedOn ?? today,
                            }}
                            submitLabel="Save"
                            onSave={(input) => save(memory.id, input)}
                            onCancel={() => setEditing(null)}
                        />
                    ) : (
                        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                            <div className="min-w-0 flex-1 basis-56">
                                <p className="break-words text-ui">{memory.text}</p>
                                <p className="mt-0.5 text-small text-secondary">{origin(memory, timeZone)}</p>
                            </div>
                            <div className="-ml-3 flex gap-1 sm:ml-0">
                                <Button
                                    variant="text"
                                    aria-label={`Edit: ${memory.text}`}
                                    onClick={() => setEditing(memory.id)}
                                >
                                    Edit
                                </Button>
                                <Button
                                    variant="text"
                                    aria-label={`Delete: ${memory.text}`}
                                    loading={busy === memory.id}
                                    onClick={(event: MouseEvent<HTMLElement>) =>
                                        void remove(memory.id, event.currentTarget)
                                    }
                                >
                                    Delete
                                </Button>
                            </div>
                        </div>
                    )}
                </li>
            ));
    }

    const preferences = rows('preference');
    const episodes = rows('episode');

    return (
        <div>
            <div
                ref={top}
                tabIndex={-1}
                className="mt-3 flex flex-col border-t border-hairline outline-none focus-visible:outline-2 focus-visible:outline-accent-text"
            >
                <Switch
                    label="Learn from what I do here"
                    checked={data.learns}
                    loading={busy === 'learns'}
                    onChange={(on) => void flip('learns', on)}
                    className="pt-4"
                />
                <p className={NOTE}>
                    From your chats, tasks, calendar and time online. Turning this off keeps what is already remembered.
                </p>
                <Switch
                    label="Let the agent use my memories"
                    checked={data.uses}
                    loading={busy === 'uses'}
                    onChange={(on) => void flip('uses', on)}
                    className="pt-4"
                />
                <ul className="mt-4 flex list-disc flex-col gap-1 pl-5 text-ui text-secondary">
                    <li>Memories are sent to the AI provider you chose with each message.</li>
                    <li>Learning from a chat makes one more small request to that provider.</li>
                    <li>
                        Time online is only a hint, not your working hours. Facedive keeps just the hours of a day you
                        used it, for 60 days.
                    </li>
                </ul>
            </div>
            {problem === null ? null : (
                <p role="alert" className="mt-3 text-small text-danger">
                    {problem}
                </p>
            )}

            <div className="mt-5">
                {editing === 'new' ? (
                    <MemoryForm
                        initial={{ kind: 'preference', text: '', happenedOn: today }}
                        submitLabel="Remember this"
                        onSave={(input) => save(null, input)}
                        onCancel={() => setEditing(null)}
                    />
                ) : (
                    <Button onClick={() => setEditing('new')}>Add a memory</Button>
                )}
            </div>

            <Group title="Preferences" empty={preferences?.length === 0 ? 'None yet.' : null}>
                {preferences}
            </Group>
            <Group title="Episodes" empty={episodes?.length === 0 ? 'None yet.' : null}>
                {episodes}
            </Group>
            <Group
                title="Habits"
                empty={
                    data.habits.length === 0
                        ? 'None yet. They are counted from your tasks and calendar after two weeks of use.'
                        : null
                }
            >
                {data.habits.map((habit) => (
                    <li key={habit.text} className={ROW}>
                        <p className="break-words text-ui">{habit.text}</p>
                        <p className="mt-0.5 text-small text-secondary">Counted {habit.basis}</p>
                    </li>
                ))}
            </Group>

            {data.memories.length === 0 ? null : asking ? (
                <div
                    ref={question}
                    tabIndex={-1}
                    role="group"
                    aria-label="Delete all memories?"
                    className="mt-6 flex flex-col gap-2 outline-none focus-visible:outline-2 focus-visible:outline-accent-text sm:flex-row sm:items-center sm:gap-3"
                >
                    <p className="flex-1 text-ui">Delete all preferences and episodes? This cannot be undone.</p>
                    <div className="flex gap-2">
                        <Button loading={busy === 'all'} onClick={(event) => void removeAll(event.currentTarget)}>
                            Delete all
                        </Button>
                        <Button variant="text" disabled={busy === 'all'} onClick={() => setAsking(false)}>
                            Keep them
                        </Button>
                    </div>
                </div>
            ) : (
                <div className="mt-6">
                    <Button
                        onClick={(event) => {
                            setAsking(true);
                            settledFocus(
                                event.currentTarget,
                                () => question.current,
                                () => '',
                                say,
                            );
                        }}
                    >
                        Delete all memories
                    </Button>
                </div>
            )}
            <div role="status" aria-live="polite" className="sr-only">
                {said}
            </div>
        </div>
    );
}
