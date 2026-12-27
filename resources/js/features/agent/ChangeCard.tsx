// One change the agent made or asks about, in place in its answer: what, when, and what the person can do about it
// (BH-AGT-10 to 15).

import { useEffect, useRef, useState } from 'react';
import type { MouseEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { settledFocus, useSay } from './status';
import type { Change } from '@/types';

type Props = {
    change: Change;
    /** Why Undo or an answer was refused, when it was; shown in place of Undo, and above the buttons of a question. */
    refusal: string | undefined;
    onUndo: (change: Change) => Promise<void>;
    onAnswer: (change: Change, remove: boolean) => Promise<void>;
    /** Only what happened, with nothing to press. */
    readOnly?: boolean;
};

const VERB: Record<Change['action'], string> = { add: 'Added', edit: 'Changed', delete: 'Deleted' };

/** What the person reads beside the title, by where the change stands. */
export function changeWords({ action, state, itemKind }: Change): string {
    if (state === 'undone') return action === 'add' ? 'Removed again' : 'Undone';
    if (state === 'kept') return 'Kept';
    if (state === 'asked') return `Delete this ${itemKind}?`;
    return VERB[action];
}

export function ChangeCard({ change, refusal, onUndo, onAnswer, readOnly = false }: Props) {
    const [busy, setBusy] = useState<'undo' | 'delete' | 'keep' | null>(null);
    const say = useSay();
    const card = useRef<HTMLDivElement>(null);
    const now = useRef({ change, refusal });
    useEffect(() => {
        now.current = { change, refusal };
    });

    async function run(which: 'undo' | 'delete' | 'keep', event: MouseEvent<HTMLElement>, action: () => Promise<void>) {
        const pressed = event.currentTarget;
        setBusy(which);
        await action();
        setBusy(null);
        // The button is gone when the card changed, or when Undo was refused: the card takes the focus.
        settledFocus(
            pressed,
            () => card.current,
            () => {
                // A list that moved the card elsewhere has already said what became of it.
                if (card.current === null) return '';
                return now.current.refusal ?? `${changeWords(now.current.change)}: ${now.current.change.title}`;
            },
            say,
        );
        // A refused question keeps its buttons, so nothing moves the focus; the sentence is still said.
        setTimeout(() => {
            if (pressed.isConnected && now.current.refusal !== undefined) say(now.current.refusal);
        }, 0);
    }

    const { state, undoable } = change;
    // A question nobody can answer here is not put as one.
    const words = readOnly && state === 'asked' ? 'Asked to delete' : changeWords(change);

    return (
        <div
            ref={card}
            tabIndex={-1}
            role="group"
            aria-label={`${words}: ${change.title}`}
            className="flex flex-wrap items-center gap-x-2 gap-y-1 rounded-row bg-hover px-2.5 py-2 focus-visible:outline-2 focus-visible:outline-accent-text"
        >
            <Icon
                name={change.itemKind === 'task' ? 'check-square' : 'calendar'}
                size={16}
                className="flex-none text-secondary"
            />
            <div className="min-w-0 flex-1 basis-40">
                <p
                    className={`break-words text-ui font-medium ${state === 'undone' ? 'text-secondary line-through' : state === 'kept' ? 'text-secondary' : 'text-text'}`}
                >
                    {change.title}
                </p>
                <p className="break-words text-small text-secondary">
                    {words}
                    {change.detail === '' ? '' : ` · ${change.detail}`}
                </p>
            </div>
            {state === 'asked' && refusal !== undefined ? (
                <p className="flex-none basis-full text-small text-secondary">{refusal}</p>
            ) : null}
            {readOnly ? null : state === 'asked' ? (
                <div className="flex flex-none gap-1">
                    <Button
                        size="md"
                        loading={busy === 'delete'}
                        disabled={busy === 'keep'}
                        onClick={(event) => void run('delete', event, () => onAnswer(change, true))}
                    >
                        Delete
                    </Button>
                    <Button
                        size="md"
                        variant="text"
                        loading={busy === 'keep'}
                        disabled={busy === 'delete'}
                        onClick={(event) => void run('keep', event, () => onAnswer(change, false))}
                    >
                        Keep
                    </Button>
                </div>
            ) : state === 'applied' && undoable && refusal !== undefined ? (
                <p className="flex-none basis-full text-small text-secondary">{refusal}</p>
            ) : state === 'applied' && undoable ? (
                <Button
                    size="md"
                    variant="text"
                    loading={busy === 'undo'}
                    onClick={(event) => void run('undo', event, () => onUndo(change))}
                    aria-label={`Undo: ${change.title}`}
                >
                    <Icon name="undo" size={14} />
                    Undo
                </Button>
            ) : null}
        </div>
    );
}
