// Settings > Connected apps (BH-CON-06, BH-CON-09, BH-CON-16): the address to paste, the apps that are connected, the
// delete questions they asked, what they changed, and the schedules they reported.
// Mounted when the shared prop `connections` is not null, and for a Basic person, who keeps what they had.

import { usePage } from '@inertiajs/react';
import { useId, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { agentApi, notDeleted } from '@/features/agent/api';
import { ChangeCard, changeWords } from '@/features/agent/ChangeCard';
import { SayProvider, settledFocus, useStatus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import { useNeedsPro } from '@/features/billing/access';
import { NeedsPro } from '@/features/billing/NeedsPro';
import { isLocalAddress } from '@/features/connect/address';
import { connectApi } from '@/features/connect/api';
import { ago } from '@/features/connect/time';
import { useApps } from '@/features/connect/useApps';
import type { Problem } from '@/features/connect/useApps';
import { cleanName } from '@/lib/text';
import { useCopy } from '@/lib/useCopy';
import { RepeatingTask, ReportedSchedules } from './AppsWork';
import type { AppChange, Change, Connection, SharedProps } from '@/types';

const FOCUSABLE = 'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text';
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
    const { field, copy } = useCopy<HTMLInputElement>(address, 'Address', say);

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

function underWayWords(runs: number): string {
    if (runs === 0) return '';
    return runs === 1
        ? ' It is still working on 1 run: that run will show as handed over, and no result will come.'
        : ` It is still working on ${runs} runs: they will show as handed over, and no results will come.`;
}

type RowProps = {
    connection: Connection;
    now: number;
    onAsk: () => void;
    onEnded: (connection: Connection) => void;
    say: Say;
};

function ConnectionRow({ connection, now, onAsk, onEnded, say }: RowProps) {
    const questionId = useId();
    const name = cleanName(connection.name);
    const [asking, setAsking] = useState(false);
    const [ending, setEnding] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const row = useRef<HTMLLIElement>(null);
    const question = useRef<HTMLDivElement>(null);

    function ask(event: MouseEvent<HTMLElement>) {
        setAsking(true);
        onAsk();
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
            onEnded(connection);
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
        <li
            ref={row}
            tabIndex={-1}
            data-connection={connection.id}
            className={cx('flex flex-col gap-2 border-b border-hairline py-4', FOCUSABLE)}
        >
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
                    aria-describedby={questionId}
                    className="flex flex-col gap-2 focus-visible:outline-2 focus-visible:outline-accent-text sm:flex-row sm:items-center sm:gap-3"
                >
                    <p id={questionId} className="flex-1 text-ui">
                        {`Disconnect this app? It loses access from its next request.${underWayWords(connection.workUnderWay)} What it changed stays, and you can still undo it.`}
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
    problem: Problem | null;
    onUndo: (change: Change) => Promise<void>;
    onAnswer: (change: Change, remove: boolean) => Promise<void>;
};

function ChangeList({ changes, now, refused, problem, onUndo, onAnswer }: ChangesProps) {
    return (
        <ul className="mt-2 flex flex-col gap-3">
            {changes.map((change) => (
                <li key={change.id} data-change={change.id} className="flex flex-col gap-1">
                    <p className="break-words text-small text-secondary">
                        {`${cleanName(change.app)} · ${ago(change.at, now)}`}
                    </p>
                    <ChangeCard change={change} refusal={refused[change.id]} onUndo={onUndo} onAnswer={onAnswer} />
                    {problem?.id !== change.id ? null : (
                        <p role="alert" className="text-small text-danger">
                            {problem.message}
                        </p>
                    )}
                </li>
            ))}
        </ul>
    );
}

export function AppsPane({ onPlan }: { onPlan: () => void }) {
    const basic = useNeedsPro();
    const page = usePage<SharedProps>();
    const { apps, failure, retry, refused, problem, decide, recount, ended, more, loadingMore, moreFailure } =
        useApps();
    const [now] = useState(() => Date.now());
    const [said, say] = useStatus();
    const pane = useRef<HTMLDivElement>(null);

    /** After the render that took the focused row or card away, the focus goes to what is there and `words` are said. */
    function moveTo(words: string, ...selectors: string[]) {
        setTimeout(() => {
            for (const selector of selectors) {
                const target = pane.current?.querySelector<HTMLElement>(selector);
                if (target) {
                    target.focus();
                    break;
                }
            }
            say(words);
        }, 0);
    }

    const card = (change: Change) => `[data-change="${change.id}"] [role="group"]`;

    async function answer(change: Change, remove: boolean) {
        // The question that takes its place, or the one before it; with none left, the change where it now stands.
        const at = apps?.asked.findIndex(({ id }) => id === change.id) ?? -1;
        const next = apps?.asked[at + 1] ?? apps?.asked[at - 1] ?? change;
        const result = await decide(change, async () =>
            notDeleted(await agentApi.answerChange(change.id, remove), change, 'the app'),
        );
        if (result.ok) moveTo(`${changeWords(result.value)}: ${result.value.title}`, card(next), card(change));
        else if (result.code === 'answered') moveTo(result.message, card(next), card(change));
    }

    function disconnected(connection: Connection) {
        const at = apps?.connections.findIndex(({ id }) => id === connection.id) ?? -1;
        const next = apps?.connections[at + 1] ?? apps?.connections[at - 1];
        ended(connection);
        moveTo(
            `${cleanName(connection.name)} disconnected`,
            next === undefined ? '[aria-labelledby="apps-connected"]' : `[data-connection="${next.id}"]`,
        );
    }

    const needs = basic ? (
        <NeedsPro feature="apps" onSeePlan={onPlan} className="mt-3 border-t border-hairline pt-5" />
    ) : null;

    if (apps === null) {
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
                        <p role="alert" className="text-danger">
                            {failure}
                        </p>
                        <Button onClick={retry}>Try again</Button>
                    </div>
                )}
            </div>
        );
    }

    const decided = {
        refused,
        problem,
        now,
        onUndo: async (change: Change) => {
            await decide(change, () => agentApi.undoChange(change.id));
        },
        onAnswer: answer,
    };

    return (
        <SayProvider value={say}>
            <div ref={pane}>
                {needs ?? (
                    <>
                        <Address address={apps.address} say={say} />
                        <Steps />
                        <RepeatingTask say={say} />
                    </>
                )}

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

                <section aria-labelledby="apps-connected" tabIndex={-1} className={FOCUSABLE}>
                    <h3 id="apps-connected" className={SECTION_HEADING}>
                        Connected apps
                    </h3>
                    {apps.connections.length === 0 ? (
                        <p className="mt-2 border-t border-hairline pt-4 text-ui text-secondary">
                            {basic ? 'No app is connected.' : 'No app is connected. Follow the steps above to add one.'}
                        </p>
                    ) : (
                        <ul className="mt-2 border-t border-hairline">
                            {apps.connections.map((connection) => (
                                <ConnectionRow
                                    key={connection.id}
                                    connection={connection}
                                    now={now}
                                    say={say}
                                    onAsk={() => void recount()}
                                    onEnded={disconnected}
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
                    {apps.changes.length === 0 ? (
                        <p className="mt-2 border-t border-hairline pt-4 text-ui text-secondary">
                            {basic
                                ? 'Nothing yet.'
                                : 'Nothing yet. What connected apps add or change shows up here, newest first, with Undo.'}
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
                            <Button
                                loading={loadingMore}
                                onClick={() => void more().then((shown) => shown && say('More changes shown'))}
                            >
                                Show more
                            </Button>
                        </div>
                    )}
                </section>

                <div role="status" aria-live="polite" className="sr-only">
                    {said}
                </div>
            </div>
        </SayProvider>
    );
}
