// Settings > Connections: Google Calendar, Slack and Drive, each connected and disconnected by itself (BR-EXT-01).

import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Button, SelectControl, Switch, buttonClasses } from '@/components/ui';
import { Spinner } from '@/components/ui/Spinner';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { clock } from '@/features/calendar/dates';
import { connectionsApi, connectionsIn, loadConnections } from '@/features/connections/api';
import type { Outcome } from '@/lib/http';
import type { Integrations, SharedProps } from '@/types';

const DEFAULT_PLAN_MINUTE = 8 * 60;
const PLAN_MINUTES = Array.from({ length: 96 }, (_, index) => index * 15);

function Row({ name, note, children }: { name: string; note: string; children: ReactNode }) {
    return (
        <section
            aria-label={name}
            tabIndex={-1}
            className="grid gap-2 border-b border-hairline py-4 outline-none focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text sm:grid-cols-[180px_minmax(0,1fr)] sm:gap-4"
        >
            <div>
                <h3 className="text-ui font-medium">{name}</h3>
                <p className="mt-0.5 text-small text-secondary">{note}</p>
            </div>
            <div className="flex min-w-0 flex-col items-start gap-2 text-ui wrap-anywhere">{children}</div>
        </section>
    );
}

/** A visit to the server, which sends the browser on to Google or Slack: not an Inertia visit. */
function ConnectLink({ href, label, name }: { href: string; label: string; name: string }) {
    return (
        <a href={href} aria-label={`${label} ${name}`} className={buttonClasses({ variant: 'quiet' })}>
            {label}
        </a>
    );
}

/** Disconnecting removes things, so the person is told what and asked once. */
function Disconnect({ name, loses, act }: { name: string; loses: string; act: () => Promise<Outcome> }) {
    const [asking, setAsking] = useState(false);
    const [working, setWorking] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const question = useRef<HTMLDivElement>(null);
    const starter = useRef<HTMLDivElement>(null);
    const asked = useRef(false);

    useEffect(() => {
        if (asking) question.current?.focus();
        else if (asked.current) starter.current?.querySelector('button')?.focus();
        asked.current = asking;
    }, [asking]);

    async function confirm() {
        setWorking(true);
        setError(null);
        // The buttons go with the connection; the focus stays on its row.
        const row = question.current?.closest('section');
        const result = await act();
        if (result.ok) row?.focus();
        else setError(result.message);
        setWorking(false);
    }

    if (!asking) {
        return (
            <div ref={starter}>
                <Button variant="text" aria-label={`Disconnect ${name}`} onClick={() => setAsking(true)}>
                    Disconnect
                </Button>
            </div>
        );
    }

    return (
        <div
            ref={question}
            tabIndex={-1}
            role="group"
            aria-label={`Disconnect ${name}?`}
            className="flex flex-col items-start gap-2 outline-none focus-visible:outline-2 focus-visible:outline-accent-text"
        >
            <p>{loses}</p>
            <div className="flex gap-2">
                <Button loading={working} onClick={() => void confirm()}>
                    Disconnect
                </Button>
                <Button variant="text" disabled={working} onClick={() => setAsking(false)}>
                    Keep it
                </Button>
            </div>
            {error === null ? null : (
                <p role="alert" className="text-small text-danger">
                    {error}
                </p>
            )}
        </div>
    );
}

function Trouble({ service, href }: { service: string; href: string }) {
    return (
        <>
            <p role="alert" className="text-danger">
                Facedive can no longer reach {service}.
            </p>
            <ConnectLink href={href} label="Connect again" name={service} />
        </>
    );
}

function syncedWords(syncedAt: string | null, timeZone: string): string {
    const moment = syncedAt === null ? Number.NaN : Date.parse(syncedAt);
    if (Number.isNaN(moment)) return 'Not synced yet.';
    const when = new Intl.DateTimeFormat('en-GB', { timeZone, dateStyle: 'medium', timeStyle: 'short' });
    return `Last synced ${when.format(moment)}.`;
}

type Gate = { selfHost: boolean; paused: boolean };

/** The words in place of Connect when it cannot be offered; null when it can. */
function unavailable(ready: boolean, variables: string, { selfHost, paused }: Gate): ReactNode {
    if (!ready && selfHost) {
        return (
            <p className="text-secondary">
                Not set up. Whoever runs this installation adds {variables} to its settings.
            </p>
        );
    }
    return paused ? <p className="text-secondary">Included in Pro.</p> : null;
}

const PAUSED = 'Paused until you are on Pro again.';

function GoogleRow({
    google,
    gate,
    timeZone,
    onGone,
}: {
    google: Integrations['google'];
    gate: Gate;
    timeZone: string;
    onGone: () => void;
}) {
    const connected = google.email !== null;

    async function disconnect() {
        const result = await connectionsApi.disconnectGoogle();
        if (result.ok) onGone();
        return result;
    }

    return (
        <Row name="Google Calendar" note="Events go both ways. Tasks stay in Facedive.">
            {connected ? (
                <>
                    <p>Connected as {google.email}</p>
                    {google.trouble ? (
                        <Trouble service="Google Calendar" href="/google/connect" />
                    ) : (
                        <p className="text-small text-secondary">
                            {gate.paused ? PAUSED : syncedWords(google.syncedAt, timeZone)}
                        </p>
                    )}
                    <Disconnect
                        name="Google Calendar"
                        loses="Google's events leave Facedive. Events that Facedive put into Google stay there."
                        act={disconnect}
                    />
                </>
            ) : (
                (unavailable(google.ready, 'GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET', gate) ?? (
                    <ConnectLink href="/google/connect" label="Connect" name="Google Calendar" />
                ))
            )}
        </Row>
    );
}

function PlanTime({ saved, onSaved }: { saved: number | null; onSaved: (minute: number | null) => void }) {
    const [working, setWorking] = useState(false);
    const [error, setError] = useState<string | null>(null);

    async function save(minute: number | null) {
        if (working) return;
        setWorking(true);
        setError(null);
        const result = await connectionsApi.setPlanMinute(minute);
        setWorking(false);
        if (result.ok) onSaved(minute);
        else setError(result.errors?.planMinute ?? result.message);
    }

    return (
        <div className="flex w-full flex-col items-start gap-2">
            <Switch
                label="Send me my plan each day"
                checked={saved !== null}
                loading={working}
                onChange={(on) => void save(on ? DEFAULT_PLAN_MINUTE : null)}
                className="w-full"
            />
            {saved === null ? null : (
                <label className="flex items-center gap-2 text-secondary">
                    At
                    <SelectControl
                        options={(PLAN_MINUTES.includes(saved) ? PLAN_MINUTES : [...PLAN_MINUTES, saved]).map(
                            (minute) => ({ value: String(minute), label: clock(minute) }),
                        )}
                        value={String(saved)}
                        aria-disabled={working || undefined}
                        onChange={(event) => void save(Number(event.target.value))}
                        className={cx(FIELD_CLASSES, 'tabular-nums [color-scheme:dark]')}
                    />
                </label>
            )}
            {error === null ? null : (
                <p role="alert" className="text-small text-danger">
                    {error}
                </p>
            )}
        </div>
    );
}

function SlackRow({
    slack,
    gate,
    onChange,
}: {
    slack: Integrations['slack'];
    gate: Gate;
    onChange: (slack: Integrations['slack']) => void;
}) {
    async function disconnect() {
        const result = await connectionsApi.disconnectSlack();
        if (result.ok) onChange({ ...slack, team: null, trouble: false, planMinute: null });
        return result;
    }

    return (
        <Row name="Slack" note="Add tasks from Slack and get your plan there.">
            {slack.team !== null ? (
                <>
                    <p>Connected to {slack.team}</p>
                    {slack.trouble ? <Trouble service="Slack" href="/slack/connect" /> : null}
                    {gate.paused ? <p className="text-small text-secondary">{PAUSED}</p> : null}
                    {slack.trouble || gate.paused ? null : (
                        <>
                            <p className="text-small text-secondary">
                                Type <span className="text-text">/facedive buy milk tomorrow 15:00</span>, or choose Add
                                to Facedive on a message.
                            </p>
                            <PlanTime
                                saved={slack.planMinute}
                                onSaved={(planMinute) => onChange({ ...slack, planMinute })}
                            />
                        </>
                    )}
                    <Disconnect
                        name="Slack"
                        loses="The daily plan stops, and Slack can no longer add tasks. Tasks already added stay."
                        act={disconnect}
                    />
                </>
            ) : (
                (unavailable(slack.ready, 'SLACK_CLIENT_ID, SLACK_CLIENT_SECRET and SLACK_SIGNING_SECRET', gate) ?? (
                    <ConnectLink href="/slack/connect" label="Connect" name="Slack" />
                ))
            )}
        </Row>
    );
}

/** Only mounted while the section is open, so what it shows was asked for then. */
export function ConnectionsPane() {
    const page = usePage<SharedProps>();
    const [connections, setConnections] = useState<Integrations | null>(() => connectionsIn(page.props));
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    const version = page.version ?? null;
    const missing = connections === null;
    const { user, mode, flash } = page.props;
    // What connecting came back with; only on the page it came back to.
    const sentence = page.url.startsWith('/settings/connections') ? flash.status : null;

    useEffect(() => {
        if (!missing) return;
        let current = true;
        void loadConnections(version).then((result) => {
            if (!current) return;
            if (result.ok) setConnections(result.value);
            else setFailure(result.message);
        });
        return () => {
            current = false;
        };
    }, [missing, version, attempt]);

    if (connections === null) {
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

    const { google, drive, slack } = connections;
    const gate: Gate = { selfHost: mode === 'self-host', paused: user?.plan === 'basic' };
    // The platform says nothing about a connection it does not have; self-host says what is missing.
    const showGoogle = google.ready || google.email !== null || gate.selfHost;
    const showSlack = slack.ready || slack.team !== null || gate.selfHost;

    return (
        <div>
            {sentence === null ? null : (
                <p role="status" className="mt-3 text-ui">
                    {sentence}
                </p>
            )}
            <div className="mt-3 border-t border-hairline">
                {showGoogle ? (
                    <GoogleRow
                        google={google}
                        gate={gate}
                        timeZone={user?.timezone ?? 'UTC'}
                        onGone={() =>
                            setConnections((now) =>
                                now === null
                                    ? now
                                    : { ...now, google: { ...google, email: null, trouble: false, syncedAt: null } },
                            )
                        }
                    />
                ) : null}
                {showSlack ? (
                    <SlackRow
                        slack={slack}
                        gate={gate}
                        onChange={(next) => setConnections((now) => (now === null ? now : { ...now, slack: next }))}
                    />
                ) : null}
                {drive === null ? null : (
                    <Row name="Google Drive" note="Attach files to tasks. They stay in Drive.">
                        {unavailable(
                            drive.ready,
                            'GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, GOOGLE_PICKER_KEY and GOOGLE_PROJECT_NUMBER',
                            gate,
                        ) ?? (
                            <p className="text-secondary">
                                Open a task and choose Attach from Drive. Google asks you then, and Facedive sees only
                                the files you pick. There is nothing to disconnect here.
                            </p>
                        )}
                    </Row>
                )}
            </div>
            {!showGoogle && !showSlack && drive === null ? (
                <p className="mt-4 text-ui text-secondary">No connections are available yet.</p>
            ) : null}
        </div>
    );
}
