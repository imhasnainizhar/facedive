// One message and what came of it: the answer as it grows, what the agent is doing, its changes, and how it ended.

import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { Spinner } from '@/components/ui/Spinner';
import { AnswerText } from './AnswerText';
import { ChangeCard } from './ChangeCard';
import type { Agent } from './store';
import type { Change, Turn } from '@/types';

type Props = {
    turn: Turn;
    /** The newest turn of the chat: the only one that offers Try again. */
    latest: boolean;
    agent: Pick<Agent, 'undo' | 'undoAll' | 'answer' | 'retry' | 'newChat' | 'sending'>;
};

/** The changes of a turn that Undo all would undo. */
export function undoable(turn: Turn): Change[] {
    return turn.parts.flatMap((part) =>
        part.kind === 'change' && part.change.state === 'applied' && part.change.undoable ? [part.change] : [],
    );
}

function Ending({ turn, latest, agent }: Props) {
    const { notice } = turn;
    if (turn.status === 'running') return null;
    if (notice === null) {
        return turn.status === 'stopped' ? <p className="text-small text-secondary">Stopped.</p> : null;
    }
    // A chat that no longer fits cannot be retried; a limit reached has nothing to retry.
    const retry = latest && turn.status !== 'done' && notice.code !== 'too_long' && notice.code !== 'step_limit';
    return (
        <div
            role="group"
            aria-label="Problem"
            className="flex flex-col items-start gap-2 rounded-row bg-hover px-2.5 py-2"
        >
            <p className="break-words text-ui">{notice.message}</p>
            {retry ? (
                <Button onClick={() => void agent.retry(turn)} loading={agent.sending}>
                    <Icon name="refresh" size={14} />
                    Try again
                </Button>
            ) : null}
            {latest && notice.code === 'too_long' ? <Button onClick={agent.newChat}>New chat</Button> : null}
        </div>
    );
}

export function TurnView({ turn, latest, agent }: Props) {
    const running = turn.status === 'running';
    const changes = undoable(turn);
    const lastIsText = turn.parts.at(-1)?.kind === 'text';

    return (
        <section aria-label="Message and answer" className="flex flex-col gap-3">
            <div className="flex justify-end">
                <p className="max-w-[85%] whitespace-pre-wrap break-words rounded-panel bg-tint-grey px-2.5 py-1.5 text-ui">
                    {turn.message}
                </p>
            </div>
            <div className="flex flex-col gap-2">
                {turn.parts.map((part, at) =>
                    part.kind === 'text' ? (
                        <AnswerText key={at} text={part.text} />
                    ) : (
                        <ChangeCard
                            key={part.change.id}
                            change={part.change}
                            onUndo={agent.undo}
                            onAnswer={agent.answer}
                        />
                    ),
                )}
                {changes.length >= 2 ? (
                    <div className="-ml-3">
                        <Button variant="text" onClick={() => void agent.undoAll(turn)}>
                            <Icon name="undo" size={14} />
                            Undo all
                        </Button>
                    </div>
                ) : null}
                {running && (turn.activity !== null || !lastIsText) ? (
                    <p className="flex items-center gap-2 text-ui text-secondary">
                        <Spinner />
                        {turn.activity ?? 'Thinking'}
                    </p>
                ) : null}
                <Ending turn={turn} latest={latest} agent={agent} />
            </div>
        </section>
    );
}
