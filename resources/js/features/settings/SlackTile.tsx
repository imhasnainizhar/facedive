import { useState } from 'react';
import { SelectControl, Switch } from '@/components/ui';
import { FIELD_CLASSES } from '@/components/ui/TextField';
import { cx } from '@/components/ui/cx';
import { PlanNotice } from '@/features/billing/NeedsPro';
import { clock } from '@/features/calendar/dates';
import type { Say } from '@/features/agent/status';
import { connectionsApi } from '@/features/connections/api';
import type { Failure } from '@/lib/http';
import type { Integrations } from '@/types';
import { Disconnect, Tile, Trouble, Unconnected } from './ConnectionTile';
import { PAUSED, statusOf } from './connectionGate';
import type { Gate } from './connectionGate';

const DEFAULT_PLAN_MINUTE = 8 * 60;
const PLAN_MINUTES = Array.from({ length: 96 }, (_, index) => index * 15);
const NAME = 'Slack';
const NOTE = 'Add tasks from Slack and get your plan there.';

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

type Props = {
    slack: Integrations['slack'];
    gate: Gate;
    onChange: (slack: Integrations['slack']) => void;
    onPlan: () => void;
    say: Say;
};

export function SlackTile({ slack, gate, onChange, onPlan, say }: Props) {
    async function disconnect() {
        const result = await connectionsApi.disconnectSlack();
        if (result.ok) onChange({ ...slack, team: null, trouble: false, planMinute: null });
        return result;
    }

    if (slack.team === null) {
        return (
            <Unconnected
                name={NAME}
                note={NOTE}
                icon="hash"
                href="/slack/connect"
                feature="slack"
                ready={slack.ready}
                variables="SLACK_CLIENT_ID, SLACK_CLIENT_SECRET and SLACK_SIGNING_SECRET"
                gate={gate}
                onPlan={onPlan}
            />
        );
    }

    const status = statusOf({ gate, connected: true, trouble: slack.trouble });

    return (
        <Tile
            name={NAME}
            note={NOTE}
            icon="hash"
            status={status}
            details={{
                label: 'Manage',
                content: (
                    <>
                        {gate.paused || slack.trouble ? null : (
                            <>
                                <p className="text-small text-secondary">
                                    Type <span className="text-text">/facedive buy milk tomorrow 15:00</span>, or choose
                                    Add to Facedive on a message.
                                </p>
                                <PlanTime
                                    saved={slack.planMinute}
                                    onSaved={(planMinute) => onChange({ ...slack, planMinute })}
                                    onPlan={onPlan}
                                />
                            </>
                        )}
                        <Disconnect
                            name={NAME}
                            loses="The daily plan stops, and Slack can no longer add tasks. Tasks already added stay."
                            act={disconnect}
                            say={say}
                        />
                    </>
                ),
            }}
        >
            <p>Connected to {slack.team}</p>
            {gate.paused ? (
                <PlanNotice wall={PAUSED} onPlan={onPlan} />
            ) : slack.trouble ? (
                <Trouble service={NAME} href="/slack/connect" />
            ) : null}
        </Tile>
    );
}
