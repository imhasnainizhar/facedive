// One change the agent made or asks about, in place in its answer: what, when, and what the person can do about it
// (BH-AGT-10 to 15).

import { useState } from 'react';
import { Button } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import type { Change } from '@/types';

type Props = {
    change: Change;
    onUndo: (change: Change) => Promise<void>;
    onAnswer: (change: Change, remove: boolean) => Promise<void>;
};

const VERB: Record<Change['action'], string> = { add: 'Added', edit: 'Changed', delete: 'Deleted' };

/** What the person reads beside the title, by where the change stands. */
function label({ action, state, itemKind }: Change): string {
    if (state === 'undone') return action === 'add' ? 'Removed again' : 'Undone';
    if (state === 'kept') return 'Kept';
    if (state === 'asked') return `Delete this ${itemKind}?`;
    return VERB[action];
}

export function ChangeCard({ change, onUndo, onAnswer }: Props) {
    const [busy, setBusy] = useState<'undo' | 'delete' | 'keep' | null>(null);

    async function run(which: 'undo' | 'delete' | 'keep', action: () => Promise<void>) {
        setBusy(which);
        await action();
        setBusy(null);
    }

    const { state, undoable } = change;

    return (
        <div
            role="group"
            aria-label={`${label(change)}: ${change.title}`}
            className="flex flex-wrap items-center gap-x-2 gap-y-1 rounded-row bg-hover px-2.5 py-2"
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
                    {label(change)}
                    {change.detail === '' ? '' : ` · ${change.detail}`}
                </p>
            </div>
            {state === 'asked' ? (
                <div className="flex flex-none gap-1">
                    <Button
                        size="md"
                        loading={busy === 'delete'}
                        disabled={busy === 'keep'}
                        onClick={() => void run('delete', () => onAnswer(change, true))}
                    >
                        Delete
                    </Button>
                    <Button
                        size="md"
                        variant="text"
                        loading={busy === 'keep'}
                        disabled={busy === 'delete'}
                        onClick={() => void run('keep', () => onAnswer(change, false))}
                    >
                        Keep
                    </Button>
                </div>
            ) : state === 'applied' && undoable ? (
                <Button
                    size="md"
                    variant="text"
                    loading={busy === 'undo'}
                    onClick={() => void run('undo', () => onUndo(change))}
                    aria-label={`Undo: ${change.title}`}
                >
                    <Icon name="undo" size={14} />
                    Undo
                </Button>
            ) : null}
        </div>
    );
}
