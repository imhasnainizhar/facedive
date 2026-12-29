// Settings > Connections: Google Calendar and Slack connect and disconnect each by itself (BR-EXT-01); Drive has
// nothing to connect here.

import { usePage } from '@inertiajs/react';
import { useNeedsPro } from '@/features/billing/access';
import { NeedsPro } from '@/features/billing/NeedsPro';
import { useStatus } from '@/features/agent/status';
import { useConnections } from '@/features/connections/useConnections';
import type { SharedProps } from '@/types';
import { Tile } from './ConnectionTile';
import { unavailable } from './connectionGate';
import type { Gate } from './connectionGate';
import { GoogleTile } from './GoogleTile';
import { PaneLoading } from './PaneLoading';
import { SlackTile } from './SlackTile';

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

    const driveBlocked =
        drive === null || gate.paused
            ? null
            : unavailable(
                  drive.ready,
                  'GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, GOOGLE_PICKER_KEY and GOOGLE_PROJECT_NUMBER',
                  gate,
              );
    const driveStatus = gate.paused
        ? ({ tone: 'paused', words: 'Needs Pro' } as const)
        : drive?.ready === true
          ? ({ tone: 'good', words: 'Ready' } as const)
          : ({ tone: 'idle', words: 'Not set up' } as const);

    return (
        <div>
            {sentence === null ? null : (
                <p role="status" className="mt-4 text-ui">
                    {sentence}
                </p>
            )}
            {showGoogle ? (
                <GoogleTile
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
                <SlackTile
                    slack={slack}
                    gate={gate}
                    say={say}
                    onPlan={onPlan}
                    onChange={(next) => setConnections((now) => (now === null ? now : { ...now, slack: next }))}
                />
            ) : null}
            {drive === null ? null : (
                <Tile
                    name="Google Drive"
                    note="Attach files to tasks. They stay in Drive."
                    icon="file"
                    status={driveStatus}
                    details={
                        gate.paused || driveBlocked !== null
                            ? null
                            : {
                                  label: 'How it works',
                                  content: (
                                      <p className="text-secondary">
                                          Open a task and choose Attach from Drive. Google asks you then, and Facedive
                                          sees only the files you pick. There is nothing to disconnect here.
                                      </p>
                                  ),
                              }
                    }
                >
                    {gate.paused ? <NeedsPro feature="drive" onSeePlan={onPlan} /> : driveBlocked}
                </Tile>
            )}
            {!showGoogle && !showSlack && drive === null ? (
                <p className="mt-4 text-ui text-secondary">No connections are available yet.</p>
            ) : null}
            <div role="status" aria-live="polite" className="sr-only">
                {said}
            </div>
        </div>
    );
}
