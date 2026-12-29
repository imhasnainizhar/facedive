import { PlanNotice } from '@/features/billing/NeedsPro';
import type { Say } from '@/features/agent/status';
import { connectionsApi } from '@/features/connections/api';
import type { Integrations } from '@/types';
import { Disconnect, Tile, Trouble, Unconnected } from './ConnectionTile';
import { PAUSED, statusOf } from './connectionGate';
import type { Gate } from './connectionGate';

const UNREACHABLE = "Google Calendar can't be reached right now. Facedive keeps trying.";
const NAME = 'Google Calendar';
const NOTE = 'Events go both ways. Tasks stay in Facedive.';

function syncedWords(syncedAt: string | null, timeZone: string): string {
    const moment = syncedAt === null ? Number.NaN : Date.parse(syncedAt);
    if (Number.isNaN(moment)) return 'Not synced yet.';
    const when = new Intl.DateTimeFormat('en-GB', { timeZone, dateStyle: 'medium', timeStyle: 'short' });
    return `Last synced ${when.format(moment)}.`;
}

type Props = {
    google: Integrations['google'];
    gate: Gate;
    timeZone: string;
    /** Whether Drive files can be attached here: disconnecting may take that permission with it. */
    drive: boolean;
    onGone: () => void;
    onPlan: () => void;
    say: Say;
};

export function GoogleTile({ google, gate, timeZone, drive, onGone, onPlan, say }: Props) {
    async function disconnect() {
        const result = await connectionsApi.disconnectGoogle();
        if (result.ok) onGone();
        return result;
    }

    if (google.email === null) {
        return (
            <Unconnected
                name={NAME}
                note={NOTE}
                icon="calendar"
                href="/google/connect"
                feature="google"
                ready={google.ready}
                variables="GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET"
                gate={gate}
                onPlan={onPlan}
            />
        );
    }

    const status = statusOf({
        gate,
        connected: true,
        trouble: google.trouble,
        unreachable: google.unavailable,
    });
    const working = status.tone === 'good';

    return (
        <Tile
            name={NAME}
            note={NOTE}
            icon="calendar"
            status={status}
            details={{
                label: 'Manage',
                content: (
                    <>
                        {working ? (
                            <p className="text-small text-secondary">{syncedWords(google.syncedAt, timeZone)}</p>
                        ) : null}
                        <Disconnect
                            name={NAME}
                            loses={`Google's events leave Facedive. Events that Facedive put into Google stay there.${
                                drive ? ' Attaching a Drive file may ask for permission again.' : ''
                            }`}
                            act={disconnect}
                            say={say}
                        />
                    </>
                ),
            }}
        >
            <p>Connected as {google.email}</p>
            {gate.paused ? (
                <PlanNotice wall={PAUSED} onPlan={onPlan} />
            ) : google.trouble ? (
                <Trouble service={NAME} href="/google/connect" />
            ) : google.unavailable ? (
                <p role="alert" className="text-danger">
                    {UNREACHABLE}
                </p>
            ) : null}
        </Tile>
    );
}
