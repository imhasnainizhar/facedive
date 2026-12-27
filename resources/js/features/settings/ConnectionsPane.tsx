// Settings > Connections: Google Calendar and Slack connect and disconnect each by itself (BR-EXT-01); Drive has
// nothing to connect here.

import { usePage } from '@inertiajs/react';
import { useRef, useState } from 'react';
import type { MouseEvent, ReactNode } from 'react';
import { Button, SelectControl, Switch, buttonClasses } from '@/components/ui';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { useNeedsPro } from '@/features/billing/access';
import type { Wall } from '@/features/billing/access';
import { NeedsPro, PlanNotice } from '@/features/billing/NeedsPro';
import { clock } from '@/features/calendar/dates';
import { settledFocus, useStatus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import { connectionsApi } from '@/features/connections/api';
import { useConnections } from '@/features/connections/useConnections';
import type { Failure, Outcome } from '@/lib/http';
import type { Integrations, SharedProps } from '@/types';
import { Confirm, useConfirm } from './Confirm';
import { PaneLoading } from './PaneLoading';

const DEFAULT_PLAN_MINUTE = 8 * 60;
const PLAN_MINUTES = Array.from({ length: 96 }, (_, index) => index * 15);

function Row({ name, note, children }: { name: string; note: string; children: ReactNode }) {
    return (
        <section
            aria-label={name}
            tabIndex={-1}
            className="grid gap-2 border-b border-hairline py-4 focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text sm:grid-cols-[180px_minmax(0,1fr)] sm:gap-4"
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
function Disconnect({ name, loses, act, say }: { name: string; loses: string; act: () => Promise<Outcome>; say: Say }) {
    const [working, setWorking] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const opener = useRef<HTMLButtonElement>(null);
    const { asking, question, ask, keep } = useConfirm(() => opener.current, say);

    async function confirm(event: MouseEvent<HTMLElement>) {
        const pressed = event.currentTarget;
        setWorking(true);
        setError(null);
        // The buttons go with the connection; the focus stays on its row.
        const row = pressed.closest('section');
        const result = await act();
        if (!result.ok) setError(result.message);
        setWorking(false);
        settledFocus(
            pressed,
            () => row,
            () => `${name} disconnected`,
            say,
        );
    }

    if (!asking) {
        return (
            <div>
                <Button ref={opener} variant="text" aria-label={`Disconnect ${name}`} onClick={ask}>
                    Disconnect
                </Button>
            </div>
        );
    }

    return (
        <>
            <Confirm
                ref={question}
                label={`Disconnect ${name}?`}
                question={loses}
                confirmLabel="Disconnect"
                busy={working}
                onConfirm={(event) => void confirm(event)}
                onKeep={keep}
                stacked
            />
            {error === null ? null : (
                <p role="alert" className="text-small text-danger">
                    {error}
                </p>
            )}
        </>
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
function unavailable(ready: boolean, variables: string, { selfHost }: Gate): ReactNode {
    if (!ready && selfHost) {
        return (
            <p className="text-secondary">
                Not set up. Whoever runs this installation adds {variables} to its settings.
            </p>
        );
    }
    return null;
}

const PAUSED: Wall = { sentence: 'Paused until you are on Pro again.', button: 'See Pro' };
const UNREACHABLE = "Google Calendar can't be reached right now. Facedive keeps trying.";

function GoogleRow({
    google,
    gate,
    timeZone,
    drive,
    onGone,
    onPlan,
    say,
}: {
    google: Integrations['google'];
    gate: Gate;
    timeZone: string;
    /** Whether Drive files can be attached here: disconnecting may take that permission with it. */
    drive: boolean;
    onGone: () => void;
    onPlan: () => void;
    say: Say;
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
                    {gate.paused ? (
                        <PlanNotice wall={PAUSED} onPlan={onPlan} />
                    ) : google.trouble ? (
                        <Trouble service="Google Calendar" href="/google/connect" />
                    ) : google.unavailable ? (
                        <p role="alert" className="text-danger">
                            {UNREACHABLE}
                        </p>
                    ) : (
                        <p className="text-small text-secondary">{syncedWords(google.syncedAt, timeZone)}</p>
                    )}
                    <Disconnect
                        name="Google Calendar"
                        loses={`Google's events leave Facedive. Events that Facedive put into Google stay there.${
                            drive ? ' Attaching a Drive file may ask for permission again.' : ''
                        }`}
                        act={disconnect}
                        say={say}
                    />
                </>
            ) : gate.paused ? (
                <NeedsPro feature="google" onSeePlan={onPlan} />
            ) : (
                (unavailable(google.ready, 'GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET', gate) ?? (
                    <ConnectLink href="/google/connect" label="Connect" name="Google Calendar" />
                ))
            )}
        </Row>
    );
}

function PlanTime(props: { saved: number | null; onSaved: (minute: number | null) => void; onPlan: () => void }) {
    const { saved, onSaved, onPlan } = props;
    const [working, setWorking] = useState(false);
    const [refused, setRefused] = useState<Failure | null>(null);
    const error = refused === null ? null : (refused.errors?.planMinute ?? refused.message);

    async function save(minute: number | null) {
        if (working) return;
        setWorking(true);
        setRefused(null);
        const result = await connectionsApi.setPlanMinute(minute);
        setWorking(false);
        if (result.ok) onSaved(minute);
        else setRefused(result);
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
                <label className="flex items-center gap-2 whitespace-nowrap text-secondary">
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
            {error === null ? null : refused?.code === 'pro_only' ? (
                <PlanNotice wall={{ sentence: error, button: 'See Pro' }} onPlan={onPlan} />
            ) : (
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
    onPlan,
    say,
}: {
    slack: Integrations['slack'];
    gate: Gate;
    onChange: (slack: Integrations['slack']) => void;
    onPlan: () => void;
    say: Say;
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
                    {gate.paused ? (
                        <PlanNotice wall={PAUSED} onPlan={onPlan} />
                    ) : slack.trouble ? (
                        <Trouble service="Slack" href="/slack/connect" />
                    ) : (
                        <>
                            <p className="text-small text-secondary">
                                Type <span className="text-text">/facedive buy milk tomorrow 15:00</span>, or choose Add
                                to Facedive on a message.
                            </p>
                            <PlanTime
                                saved={slack.planMinute}
                                onSaved={(planMinute) => onChange({ ...slack, planMinute })}
                                onPlan={onPlan}
                            />
                        </>
                    )}
                    <Disconnect
                        name="Slack"
                        loses="The daily plan stops, and Slack can no longer add tasks. Tasks already added stay."
                        act={disconnect}
                        say={say}
                    />
                </>
            ) : gate.paused ? (
                <NeedsPro feature="slack" onSeePlan={onPlan} />
            ) : (
                (unavailable(slack.ready, 'SLACK_CLIENT_ID, SLACK_CLIENT_SECRET and SLACK_SIGNING_SECRET', gate) ?? (
                    <ConnectLink href="/slack/connect" label="Connect" name="Slack" />
                ))
            )}
        </Row>
    );
}

/** Only mounted while the section is open, so what it shows was asked for then. */
export function ConnectionsPane({ onPlan }: { onPlan: () => void }) {
    const basic = useNeedsPro();
    const page = usePage<SharedProps>();
    const { value: connections, setValue: setConnections, failure, retry } = useConnections(true);
    const [said, say] = useStatus();
    const { user, mode, flash } = page.props;
    // What connecting came back with; only on the page it came back to.
    const sentence = page.url.startsWith('/settings/connections') ? flash.status : null;

    if (connections === null) return <PaneLoading failure={failure} onRetry={retry} />;

    const { google, drive, slack } = connections;
    const gate: Gate = { selfHost: mode === 'self-host', paused: basic };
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
                        drive={drive?.ready === true}
                        say={say}
                        onPlan={onPlan}
                        onGone={() =>
                            setConnections((now) =>
                                now === null
                                    ? now
                                    : {
                                          ...now,
                                          google: {
                                              ...google,
                                              email: null,
                                              trouble: false,
                                              unavailable: false,
                                              syncedAt: null,
                                          },
                                      },
                            )
                        }
                    />
                ) : null}
                {showSlack ? (
                    <SlackRow
                        slack={slack}
                        gate={gate}
                        say={say}
                        onPlan={onPlan}
                        onChange={(next) => setConnections((now) => (now === null ? now : { ...now, slack: next }))}
                    />
                ) : null}
                {drive === null ? null : (
                    <Row name="Google Drive" note="Attach files to tasks. They stay in Drive.">
                        {gate.paused ? (
                            <NeedsPro feature="drive" onSeePlan={onPlan} />
                        ) : (
                            (unavailable(
                                drive.ready,
                                'GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, GOOGLE_PICKER_KEY and GOOGLE_PROJECT_NUMBER',
                                gate,
                            ) ?? (
                                <p className="text-secondary">
                                    Open a task and choose Attach from Drive. Google asks you then, and Facedive sees
                                    only the files you pick. There is nothing to disconnect here.
                                </p>
                            ))
                        )}
                    </Row>
                )}
            </div>
            {!showGoogle && !showSlack && drive === null ? (
                <p className="mt-4 text-ui text-secondary">No connections are available yet.</p>
            ) : null}
            <div role="status" aria-live="polite" className="sr-only">
                {said}
            </div>
        </div>
    );
}
