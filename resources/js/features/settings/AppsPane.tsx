// Settings > Connected apps (BH-CON-06, BH-CON-09, BH-CON-16): the address to paste, the apps that are connected, the
// delete questions they asked, what they changed, and the schedules they reported.
// Mounted when the shared prop `connections` is not null, and for a Basic person, who keeps what they had.

import { usePage } from '@inertiajs/react';
import { useRef, useState } from 'react';
import { Button } from '@/components/ui/Button';
import { agentApi, notDeleted } from '@/features/agent/api';
import { changeWords } from '@/features/agent/ChangeCard';
import { SayProvider, useStatus } from '@/features/agent/status';
import { useNeedsPro } from '@/features/billing/access';
import { NeedsPro } from '@/features/billing/NeedsPro';
import { useApps } from '@/features/connect/useApps';
import { cleanName } from '@/lib/text';
import type { Change, Connection, SharedProps } from '@/types';
import { Address, Steps } from './AppsConnect';
import { ChangeList, ConnectionRow } from './AppsRows';
import { RepeatingTask, ReportedSchedules } from './AppsWork';
import { PaneLoading } from './PaneLoading';
import { Card } from './kit';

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

    const needs = basic ? <NeedsPro feature="apps" onSeePlan={onPlan} /> : null;

    if (apps === null) {
        return (
            <PaneLoading failure={failure} onRetry={retry}>
                {needs}
            </PaneLoading>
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
                {basic ? (
                    <Card>
                        <div className="py-4">{needs}</div>
                    </Card>
                ) : (
                    <>
                        <Card>
                            <Address address={apps.address} say={say} />
                            <Steps />
                        </Card>
                        <RepeatingTask say={say} />
                    </>
                )}

                {apps.asked.length === 0 ? null : (
                    <Card
                        id="apps-asked"
                        title={`Waiting for your answer (${apps.asked.length})`}
                        note="An app can only ask. Nothing is deleted until you say so."
                    >
                        <ChangeList changes={apps.asked} {...decided} />
                    </Card>
                )}

                <Card id="apps-connected" title="Connected apps" refocusWhenEmptied>
                    {apps.connections.length === 0 ? (
                        <p className="py-4 text-ui text-secondary">
                            {basic ? 'No app is connected.' : 'No app is connected. Follow the steps above to add one.'}
                        </p>
                    ) : (
                        <ul className="divide-y divide-hairline">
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
                </Card>

                <ReportedSchedules schedules={apps.reported} now={now} timeZone={page.props.user?.timezone ?? 'UTC'} />

                <Card id="apps-changes" title="Changes by apps">
                    {apps.changes.length === 0 ? (
                        <p className="py-4 text-ui text-secondary">
                            {basic
                                ? 'Nothing yet.'
                                : 'Nothing yet. What connected apps add or change shows up here, newest first, with Undo.'}
                        </p>
                    ) : (
                        <ChangeList changes={apps.changes} {...decided} />
                    )}
                    {moreFailure === null ? null : (
                        <p role="alert" className="py-3 text-small text-danger">
                            {moreFailure}
                        </p>
                    )}
                    {apps.more === null ? null : (
                        <div className="py-4">
                            <Button
                                loading={loadingMore}
                                onClick={() => void more().then((shown) => shown && say('More changes shown'))}
                            >
                                Show more
                            </Button>
                        </div>
                    )}
                </Card>

                <div role="status" aria-live="polite" className="sr-only">
                    {said}
                </div>
            </div>
        </SayProvider>
    );
}
