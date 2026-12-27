// Settings > Connected apps (BH-CON-06, BH-CON-09, BH-CON-16): the address to paste, the apps that are connected, the
// delete questions they asked, what they changed, and the schedules they reported. Only mounted when the shared prop `connections` is not null.

import { router, usePage } from '@inertiajs/react';
import { useEffect, useId, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { agentApi } from '@/features/agent/api';
import { ChangeCard } from '@/features/agent/ChangeCard';
import { SayProvider, settledFocus, useStatus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import { isLocalAddress } from '@/features/connect/address';
import { connectApi, parseAppSettings } from '@/features/connect/api';
import { cleanName } from '@/features/connect/consent';
import { appendPage, settle } from '@/features/connect/list';
import { ago } from '@/features/connect/time';
import { RepeatingTask, ReportedSchedules } from './AppsWork';
import type { AppChange, AppSettingsProps, Change, Connection, SharedProps } from '@/types';

const FOCUSABLE =
    'outline-none focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text';
const SECTION_HEADING = 'mt-8 text-body font-semibold';

const STEPS: readonly { app: string; steps: readonly string[] }[] = [
    {
        app: 'Claude',
        steps: [
            'Open Settings, then Connectors, and choose to add a custom connector.',
            'Paste the address above and confirm.',
            'Claude opens Facedive. Check the app and the site it returns to, then press Allow.',
        ],
    },
    {
        app: 'ChatGPT',
        steps: [
            'Open Settings, then Apps. Adding an app by its address may need developer mode or a plan that allows it.',
            'Add a custom app and paste the address above.',
            'ChatGPT opens Facedive. Check the app and the site it returns to, then press Allow.',
        ],
    },
];

function Address({ address, say }: { address: string; say: Say }) {
    const id = useId();
    const field = useRef<HTMLInputElement>(null);

    async function copy() {
        field.current?.select();
        try {
            await navigator.clipboard.writeText(address);
            say('Address copied');
        } catch {
            // The text is selected, so the person can copy it by hand.
            say('Address selected. Press Control C or Command C to copy it.');
        }
    }

    return (
        <div className="mt-3 border-t border-hairline pt-4">
            <label htmlFor={id} className="text-ui font-medium">
                Address
            </label>
            <p className="mt-0.5 text-small text-secondary">Paste this into the app you want to connect.</p>
            <div className="mt-2 flex flex-col gap-2 sm:flex-row">
                <input
                    ref={field}
                    id={id}
                    readOnly
                    value={address}
                    onFocus={(event) => event.currentTarget.select()}
                    spellCheck={false}
                    className={cx(FIELD_CLASSES, 'min-w-0 sm:flex-1')}
                />
                <Button onClick={() => void copy()}>Copy address</Button>
            </div>
            {isLocalAddress(address) ? (
                <p className="mt-2 text-small text-secondary">
                    This address only works on this computer. Claude and ChatGPT reach Facedive from their own servers,
                    so they need an address on the internet.
                </p>
            ) : null}
        </div>
    );
}

function Steps() {
    return (
        <div className="mt-6 flex flex-col gap-5">
            {STEPS.map(({ app, steps }) => (
                <section key={app} aria-label={`Connect ${app}`}>
                    <h3 className="text-ui font-medium">{`In ${app}`}</h3>
                    <ol className="mt-1.5 flex list-decimal flex-col gap-1 pl-5 text-ui text-secondary">
                        {steps.map((step) => (
                            <li key={step}>{step}</li>
                        ))}
                    </ol>
                </section>
            ))}
            <p className="text-small text-secondary">
                These steps follow what each company has published. Menu names change, and we have not yet tried them
                with a real account.
            </p>
        </div>
    );
}

type RowProps = { connection: Connection; now: number; onEnded: (id: string) => void; say: Say };

function ConnectionRow({ connection, now, onEnded, say }: RowProps) {
    const name = cleanName(connection.name);
    const [asking, setAsking] = useState(false);
    const [ending, setEnding] = useState(false);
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
        setError(null);
        settledFocus(
            event.currentTarget,
            () => row.current,
            () => '',
            say,
        );
    }

    async function end(event: MouseEvent<HTMLElement>) {
        const pressed = event.currentTarget;
        setEnding(true);
        setError(null);
        const result = await connectApi.disconnect(connection.id);
        setEnding(false);
        // Already gone counts as done: the person asked for it not to be connected.
        if (result.ok || result.code === 'gone') {
            say(`${name} disconnected`);
            onEnded(connection.id);
            return;
        }
        setError(result.message);
        settledFocus(
            pressed,
            () => row.current,
            () => result.message,
            say,
        );
    }

    return (
        <li ref={row} tabIndex={-1} className={cx('flex flex-col gap-2 border-b border-hairline py-4', FOCUSABLE)}>
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-4">
                <div className="min-w-0 flex-1">
                    <p className="break-words text-ui font-medium">{name}</p>
                    <p className="break-words text-small text-secondary">
                        {`Returns to ${connection.host} · Connected ${ago(connection.connectedAt, now)} · `}
                        {connection.lastUsedAt === null
                            ? 'Not used yet'
                            : `Last used ${ago(connection.lastUsedAt, now)}`}
                    </p>
                </div>
                {asking ? null : (
                    <Button aria-label={`Disconnect ${name}`} onClick={ask}>
                        Disconnect
                    </Button>
                )}
            </div>
            {asking ? (
                <div
                    ref={question}
                    tabIndex={-1}
                    role="group"
                    aria-label={`Disconnect ${name}?`}
                    className="flex flex-col gap-2 outline-none focus-visible:outline-2 focus-visible:outline-accent-text sm:flex-row sm:items-center sm:gap-3"
                >
                    <p className="flex-1 text-ui">
                        Disconnect this app? It loses access from its next request. What it changed stays, and you can
                        still undo it.
                    </p>
                    <div className="flex gap-2">
                        <Button
                            loading={ending}
                            aria-label={`Disconnect ${name}, confirm`}
                            onClick={(event) => void end(event)}
                        >
                            Disconnect
                        </Button>
                        <Button variant="text" disabled={ending} onClick={keep}>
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

type ChangesProps = {
    changes: readonly AppChange[];
    now: number;
    refused: Record<string, string>;
    onUndo: (change: Change) => Promise<void>;
    onAnswer: (change: Change, remove: boolean) => Promise<void>;
};

function ChangeList({ changes, now, refused, onUndo, onAnswer }: ChangesProps) {
    return (
        <ul className="mt-2 flex flex-col gap-3">
            {changes.map((change) => (
                <li key={change.id} className="flex flex-col gap-1">
                    <p className="break-words text-small text-secondary">
                        {`${cleanName(change.app)} · ${ago(change.at, now)}`}
                    </p>
                    <ChangeCard change={change} refusal={refused[change.id]} onUndo={onUndo} onAnswer={onAnswer} />
                </li>
            ))}
        </ul>
    );
}

export function AppsPane() {
    const page = usePage<SharedProps>();
    const version = page.version ?? null;
    const [apps, setApps] = useState<AppSettingsProps | null>(() => parseAppSettings({ props: page.props }));
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    const [now] = useState(() => Date.now());
    const [refused, setRefused] = useState<Record<string, string>>({});
    const [problem, setProblem] = useState<string | null>(null);
    const [loadingMore, setLoadingMore] = useState(false);
    const [moreFailure, setMoreFailure] = useState<string | null>(null);
    const [said, say] = useStatus();
    const missing = apps === null;
    const waiting = apps?.asked.length;
    const shared = page.props.connections?.waiting;

    useEffect(() => {
        if (!missing) return;
        let current = true;
        void connectApi.loadApps(version).then((result) => {
            if (!current) return;
            if (result.ok) setApps(result.value);
            else setFailure(result.message);
        });
        return () => {
            current = false;
        };
    }, [missing, version, attempt]);

    // The mark in the sidebar counts what is listed here.
    useEffect(() => {
        if (waiting !== undefined && shared !== undefined && waiting !== shared) {
            router.replaceProp('connections', { waiting });
        }
    }, [waiting, shared]);

    async function decide(change: Change, ask: () => ReturnType<typeof agentApi.undoChange>) {
        setProblem(null);
        const result = await ask();
        if (result.ok) {
            setRefused((current) => Object.fromEntries(Object.entries(current).filter(([id]) => id !== change.id)));
            setApps((current) => (current === null ? current : { ...current, ...settle(current, result.value) }));
            return;
        }
        if (result.status === 409) {
            setRefused((current) => ({ ...current, [change.id]: result.message }));
            // Answered the other way elsewhere: the list shows what it is now.
            if (result.code === 'answered') {
                const fresh = await connectApi.loadApps(version);
                if (fresh.ok) setApps(fresh.value);
            }
            return;
        }
        setProblem(result.message);
    }

    // Disconnecting an app removes what it reported (BR-CON-23).
    async function reportedAgain() {
        const fresh = await connectApi.loadApps(version);
        if (!fresh.ok) return;
        const { reported } = fresh.value;
        setApps((current) => (current === null ? current : { ...current, reported }));
    }

    async function more() {
        if (apps === null || apps.more === null || loadingMore) return;
        setLoadingMore(true);
        setMoreFailure(null);
        const result = await connectApi.loadApps(version, apps.more);
        setLoadingMore(false);
        if (!result.ok) {
            setMoreFailure(result.message);
            return;
        }
        const next = result.value;
        setApps((current) => {
            if (current === null) return current;
            const asked = new Set(current.asked.map(({ id }) => id));
            return {
                ...current,
                changes: appendPage(
                    current.changes,
                    next.changes.filter(({ id }) => !asked.has(id)),
                ),
                more: next.more,
            };
        });
        say('More changes shown');
    }

    if (apps === null) {
        return (
            <div className="mt-3 border-t border-hairline pt-5 text-ui text-secondary">
                {failure === null ? (
                    <p role="status" className="flex items-center gap-2">
                        <Spinner />
                        Loading
                    </p>
                ) : (
                    <div className="flex flex-col items-start gap-3">
                        <p role="alert" className="text-danger">
                            {failure}
                        </p>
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

    const decided = {
        refused,
        now,
        onUndo: (change: Change) => decide(change, () => agentApi.undoChange(change.id)),
        onAnswer: (change: Change, remove: boolean) => decide(change, () => agentApi.answerChange(change.id, remove)),
    };

    return (
        <SayProvider value={say}>
            <Address address={apps.address} say={say} />
            <Steps />
            <RepeatingTask say={say} />

            {apps.asked.length === 0 ? null : (
                <section aria-labelledby="apps-asked">
                    <h3 id="apps-asked" className={SECTION_HEADING}>
                        {`Waiting for your answer (${apps.asked.length})`}
                    </h3>
                    <p className="mt-1 text-ui text-secondary">
                        An app can only ask. Nothing is deleted until you say so.
                    </p>
                    <ChangeList changes={apps.asked} {...decided} />
                </section>
            )}

            <section aria-labelledby="apps-connected">
                <h3 id="apps-connected" className={SECTION_HEADING}>
                    Connected apps
                </h3>
                {apps.connections.length === 0 ? (
                    <p className="mt-2 border-t border-hairline pt-4 text-ui text-secondary">
                        No app is connected. Follow the steps above to add one.
                    </p>
                ) : (
                    <ul className="mt-2 border-t border-hairline">
                        {apps.connections.map((connection) => (
                            <ConnectionRow
                                key={connection.id}
                                connection={connection}
                                now={now}
                                say={say}
                                onEnded={(id) => {
                                    setApps((current) =>
                                        current === null
                                            ? current
                                            : {
                                                  ...current,
                                                  connections: current.connections.filter((c) => c.id !== id),
                                              },
                                    );
                                    void reportedAgain();
                                }}
                            />
                        ))}
                    </ul>
                )}
            </section>

            <ReportedSchedules schedules={apps.reported} now={now} timeZone={page.props.user?.timezone ?? 'UTC'} />

            <section aria-labelledby="apps-changes">
                <h3 id="apps-changes" className={SECTION_HEADING}>
                    Changes by apps
                </h3>
                {problem === null ? null : (
                    <p role="alert" className="mt-2 text-small text-danger">
                        {problem}
                    </p>
                )}
                {apps.changes.length === 0 ? (
                    <p className="mt-2 border-t border-hairline pt-4 text-ui text-secondary">
                        Nothing yet. What connected apps add or change shows up here, newest first, with Undo.
                    </p>
                ) : (
                    <ChangeList changes={apps.changes} {...decided} />
                )}
                {moreFailure === null ? null : (
                    <p role="alert" className="mt-3 text-small text-danger">
                        {moreFailure}
                    </p>
                )}
                {apps.more === null ? null : (
                    <div className="mt-4">
                        <Button loading={loadingMore} onClick={() => void more()}>
                            Show more
                        </Button>
                    </div>
                )}
            </section>

            <div role="status" aria-live="polite" className="sr-only">
                {said}
            </div>
        </SayProvider>
    );
}
