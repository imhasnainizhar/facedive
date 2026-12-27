// One message and what came of it: the answer as it grows, what the agent is doing, its changes, and how it ended.

import { useEffect, useRef } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { Spinner } from '@/components/ui/Spinner';
import { billingWall } from '@/features/billing/access';
import { PlanNotice } from '@/features/billing/NeedsPro';
import { AnswerText } from './AnswerText';
import { ChangeCard } from './ChangeCard';
import { MemoryLine } from './MemoryLine';
import type { Agent } from './store';
import { settledFocus, useSay } from './status';
import type { Change, NoticeCode, Turn } from '@/types';

type Props = {
    turn: Turn;
    /** The newest turn of the chat: the only one that offers Try again. */
    latest: boolean;
    onPlan: () => void;
    /** An old chat of a person who can only read it: nothing to retry, undo or answer. */
    readOnly?: boolean;
    agent: Pick<Agent, 'undo' | 'undoAll' | 'answer' | 'forget' | 'retry' | 'newChat' | 'sending' | 'refused'>;
};

const NOT_RETRIED: readonly NoticeCode[] = ['too_long', 'step_limit', 'length_limit', 'no_money'];

/** The changes of a turn that Undo all would undo. */
export function undoable(turn: Turn): Change[] {
    return turn.parts.flatMap((part) =>
        part.kind === 'change' && part.change.state === 'applied' && part.change.undoable ? [part.change] : [],
    );
}

/** The delete questions of a turn that wait for Delete or Keep. */
export function asked(turn: Turn): Change[] {
    return turn.parts.flatMap((part) => (part.kind === 'change' && part.change.state === 'asked' ? [part.change] : []));
}

function Ending({ turn, latest, agent, onPlan, readOnly = false }: Props) {
    const { notice } = turn;
    if (turn.status === 'running') return null;
    if (notice === null) {
        return turn.status === 'stopped' ? <p className="text-small text-secondary">Stopped.</p> : null;
    }
    const wall = billingWall(notice.code, 'turn');
    if (wall !== null) {
        return (
            <PlanNotice
                wall={wall}
                onPlan={latest && !readOnly ? onPlan : undefined}
                className="rounded-row bg-hover px-2.5 py-2"
            />
        );
    }
    // A chat that no longer fits cannot be retried; a limit reached has nothing to retry.
    const retry = !readOnly && latest && turn.status !== 'done' && !NOT_RETRIED.includes(notice.code);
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
            {!readOnly && latest && notice.code === 'too_long' ? (
                <Button onClick={agent.newChat}>New chat</Button>
            ) : null}
        </div>
    );
}

export function TurnView({ turn, latest, agent, onPlan, readOnly = false }: Props) {
    const running = turn.status === 'running';
    const changes = undoable(turn);
    const lastIsText = turn.parts.at(-1)?.kind === 'text';
    const say = useSay();
    const section = useRef<HTMLElement>(null);
    const now = useRef(turn);
    useEffect(() => {
        now.current = turn;
    });

    function undoAll(event: MouseEvent<HTMLElement>) {
        const before = changes.length;
        const pressed = event.currentTarget;
        void agent.undoAll(turn).then(() =>
            settledFocus(
                pressed,
                () => section.current,
                () => `${before - undoable(now.current).length} of ${before} changes undone.`,
                say,
            ),
        );
    }

    return (
        <section
            ref={section}
            tabIndex={-1}
            aria-label="Message and answer"
            className="flex flex-col gap-3 focus-visible:outline-2 focus-visible:outline-accent-text"
        >
            <div className="flex justify-end">
                <p className="max-w-[85%] whitespace-pre-wrap break-words rounded-panel bg-tint-grey px-2.5 py-1.5 text-ui">
                    {turn.message}
                </p>
            </div>
            <div className="flex flex-col gap-2">
                {turn.parts.map((part, at) =>
                    part.kind === 'text' ? (
                        <AnswerText key={at} text={part.text} />
                    ) : part.kind === 'change' ? (
                        <ChangeCard
                            key={part.change.id}
                            change={part.change}
                            refusal={agent.refused[part.change.id]}
                            onUndo={agent.undo}
                            onAnswer={agent.answer}
                            readOnly={readOnly}
                        />
                    ) : (
                        <MemoryLine key={part.memory.id} memory={part.memory} onForget={agent.forget} />
                    ),
                )}
                {!readOnly && changes.length >= 2 ? (
                    <div className="-ml-3">
                        <Button variant="text" onClick={undoAll}>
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
                <Ending turn={turn} latest={latest} agent={agent} onPlan={onPlan} readOnly={readOnly} />
            </div>
        </section>
    );
}
