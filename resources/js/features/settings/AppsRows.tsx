import { useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';
import { ChangeCard } from '@/features/agent/ChangeCard';
import { settledFocus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import { connectApi } from '@/features/connect/api';
import { ago } from '@/features/connect/time';
import type { Problem } from '@/features/connect/useApps';
import { cleanName } from '@/lib/text';
import type { AppChange, Change, Connection } from '@/types';
import { Confirm, useConfirm } from './Confirm';
import { Chip, FOCUS_RING } from './kit';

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

export function ConnectionRow({ connection, now, onAsk, onEnded, say }: RowProps) {
    const name = cleanName(connection.name);
    const [ending, setEnding] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const row = useRef<HTMLLIElement>(null);
    const opener = useRef<HTMLButtonElement>(null);
    const { asking, question, ask, keep } = useConfirm(() => opener.current, say);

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
            className={cx('flex flex-col gap-2 py-4', FOCUS_RING)}
        >
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-4">
                <span className="hidden size-10 flex-none place-items-center rounded-button bg-hover sm:grid">
                    <Icon name="plug" />
                </span>
                <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                        <p className="break-words text-ui font-medium">{name}</p>
                        <Chip tone="good">Connected</Chip>
                    </div>
                    <p className="break-words text-small text-secondary">
                        {`Returns to ${connection.host} · Connected ${ago(connection.connectedAt, now)} · `}
                        {connection.lastUsedAt === null
                            ? 'Not used yet'
                            : `Last used ${ago(connection.lastUsedAt, now)}`}
                    </p>
                </div>
                {asking ? null : (
                    <Button
                        ref={opener}
                        aria-label={`Disconnect ${name}`}
                        onClick={(event) => {
                            ask(event);
                            onAsk();
                        }}
                    >
                        Disconnect
                    </Button>
                )}
            </div>
            {asking ? (
                <Confirm
                    ref={question}
                    label={`Disconnect ${name}?`}
                    question={`Disconnect this app? It loses access from its next request.${underWayWords(connection.workUnderWay)} What it changed stays, and you can still undo it.`}
                    confirmLabel="Disconnect"
                    confirmName={`Disconnect ${name}, confirm`}
                    busy={ending}
                    onConfirm={(event) => void end(event)}
                    onKeep={(event) => {
                        setError(null);
                        keep(event);
                    }}
                />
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

export function ChangeList({ changes, now, refused, problem, onUndo, onAnswer }: ChangesProps) {
    return (
        <ul className="flex flex-col gap-3 py-4">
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
