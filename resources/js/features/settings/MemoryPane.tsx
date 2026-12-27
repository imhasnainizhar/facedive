import { usePage } from '@inertiajs/react';
import { useRef } from 'react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { Switch } from '@/components/ui/Switch';
import { billingWall, useNeedsPro } from '@/features/billing/access';
import { NeedsPro, PlanNotice } from '@/features/billing/NeedsPro';
import { isValidTimeZone, wallAt } from '@/features/calendar/zone';
import { DeleteAll } from '@/features/memory/DeleteAll';
import { NEW } from '@/features/memory/drafts';
import { MemoryForm } from '@/features/memory/MemoryForm';
import { MemoryRow } from '@/features/memory/MemoryRow';
import { useMemorySettings } from '@/features/memory/useMemorySettings';
import type { Memory, MemoryKind, SharedProps } from '@/types';

const GROUP = 'mt-2 border-t border-hairline';
const ROW = 'border-b border-hairline py-3';
const NOTE = 'mt-1 text-ui text-secondary';

function Group({ title, empty, children }: { title: string; empty: string | null; children: ReactNode }) {
    return (
        <>
            <h3 className="mt-6 text-body font-semibold">{title}</h3>
            {empty === null ? <ul className={GROUP}>{children}</ul> : <p className={NOTE}>{empty}</p>}
        </>
    );
}

export function MemoryPane({ onPlan }: { onPlan: () => void }) {
    const basic = useNeedsPro();
    const zone = usePage<SharedProps>().props.user?.timezone ?? 'UTC';
    const timeZone = isValidTimeZone(zone) ? zone : 'UTC';
    const pane = useRef<HTMLDivElement>(null);
    const top = useRef<HTMLDivElement>(null);
    const settings = useMemorySettings({ pane, top });
    const { data, failure, busy, problem, editing } = settings;

    const needs = basic ? <NeedsPro feature="memory" onSeePlan={onPlan} /> : null;

    if (data === null) {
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
                        <Button onClick={settings.retry}>Try again</Button>
                    </div>
                )}
            </div>
        );
    }

    const today = wallAt(Date.now(), timeZone).date;
    const wall = billingWall(problem?.code);

    function rows(memories: readonly Memory[], kind: MemoryKind) {
        return memories
            .filter((memory) => memory.kind === kind)
            .map((memory) => (
                <MemoryRow
                    key={memory.id}
                    memory={memory}
                    timeZone={timeZone}
                    form={
                        !basic && editing === memory.id
                            ? settings.formFor(memory.id, {
                                  kind: memory.kind,
                                  text: memory.text,
                                  happenedOn: memory.happenedOn ?? today,
                              })
                            : null
                    }
                    deleting={busy === memory.id}
                    onEdit={basic ? undefined : () => settings.openForm(memory.id)}
                    onDelete={() => void settings.remove(memory.id)}
                />
            ));
    }

    const preferences = rows(data.memories, 'preference');
    const episodes = rows(data.memories, 'episode');

    return (
        <div ref={pane}>
            <div
                ref={top}
                tabIndex={-1}
                className="mt-3 flex flex-col border-t border-hairline focus-visible:outline-2 focus-visible:outline-accent-text"
            >
                {basic ? <div className="pt-5">{needs}</div> : null}
                {/* Without Pro a switch can only be turned off, so only one that is on is offered. */}
                {!basic || data.learns ? (
                    <>
                        <Switch
                            label="Learn from what I do here"
                            checked={data.learns}
                            loading={busy === 'learns'}
                            onChange={(on) => void settings.flip('learns', on)}
                            className="pt-4"
                        />
                        <p className={NOTE}>
                            From your chats, tasks, calendar and time online. Turning this off keeps what is already
                            remembered.
                        </p>
                    </>
                ) : null}
                {!basic || data.uses ? (
                    <Switch
                        label="Let the agent use my memories"
                        checked={data.uses}
                        loading={busy === 'uses'}
                        onChange={(on) => void settings.flip('uses', on)}
                        className="pt-4"
                    />
                ) : null}
                {basic ? null : (
                    <ul className="mt-4 flex list-disc flex-col gap-1 pl-5 text-ui text-secondary">
                        <li>Memories are sent to the AI provider you chose with each message.</li>
                        <li>Learning from a chat makes one more small request to that provider.</li>
                        <li>
                            Time online is only a hint, not your working hours. Facedive keeps just the hours of a day
                            you used it, for 60 days.
                        </li>
                    </ul>
                )}
            </div>
            {problem === null ? null : wall !== null ? (
                <PlanNotice wall={wall} onPlan={onPlan} className="mt-3" />
            ) : (
                <p role="alert" className="mt-3 text-small text-danger">
                    {problem.message}
                </p>
            )}

            {basic ? null : (
                <div className="mt-5">
                    {editing === NEW ? (
                        <MemoryForm
                            {...settings.formFor(NEW, { kind: 'preference', text: '', happenedOn: today })}
                            submitLabel="Remember this"
                        />
                    ) : (
                        <Button data-opens={NEW} onClick={() => settings.openForm(NEW)}>
                            Add a memory
                        </Button>
                    )}
                </div>
            )}

            {basic && preferences.length === 0 ? null : (
                <Group title="Preferences" empty={preferences.length === 0 ? 'None yet.' : null}>
                    {preferences}
                </Group>
            )}
            {basic && episodes.length === 0 ? null : (
                <Group title="Episodes" empty={episodes.length === 0 ? 'None yet.' : null}>
                    {episodes}
                </Group>
            )}
            {basic && data.habits.length === 0 ? null : (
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
            )}

            {data.memories.length === 0 && !data.online ? null : (
                <DeleteAll busy={busy === 'all'} onDelete={settings.removeAll} say={settings.say} />
            )}
            <div role="status" aria-live="polite" className="sr-only">
                {settings.said}
            </div>
        </div>
    );
}
