import { useId, useState } from 'react';
import type { ReactNode } from 'react';
import { cx } from '@/components/ui/cx';
import type { Wall } from '@/features/billing/access';
import { FOCUS_RING } from './kit';
import type { Tone } from './kit';

export type Gate = { selfHost: boolean; paused: boolean };

export const PAUSED: Wall = { sentence: 'Paused until you are on Pro again.', button: 'See Pro' };

type ConnectionState = { gate: Gate; connected: boolean; trouble?: boolean; unreachable?: boolean; blocked?: boolean };

export function statusOf(state: ConnectionState): { tone: Tone; words: string } {
    const { gate, connected, trouble = false, unreachable = false, blocked = false } = state;
    if (gate.paused) return { tone: 'paused', words: connected ? 'Paused' : 'Needs Pro' };
    if (!connected) return { tone: 'idle', words: blocked ? 'Not set up' : 'Not connected' };
    if (trouble) return { tone: 'attention', words: 'Needs you' };
    if (unreachable) return { tone: 'attention', words: 'Unreachable' };
    return { tone: 'good', words: 'Connected' };
}

function NotSetUp({ variables }: { variables: string }) {
    const [open, setOpen] = useState(false);
    const id = useId();

    return (
        <div>
            <p className="text-secondary">Set up by whoever runs this installation.</p>
            {/* A button, not <details>: the dialog's focus trap does not count a summary. */}
            <button
                type="button"
                aria-expanded={open}
                aria-controls={id}
                onClick={() => setOpen((was) => !was)}
                className={cx(
                    'rounded-row text-small text-secondary underline underline-offset-2 hover:text-text pointer-coarse:min-h-11',
                    FOCUS_RING,
                )}
            >
                Details
            </button>
            <p id={id} hidden={!open} className="text-small text-secondary">
                Settings it needs: {variables}.
            </p>
        </div>
    );
}

export function unavailable(ready: boolean, variables: string, { selfHost }: Gate): ReactNode {
    return !ready && selfHost ? <NotSetUp variables={variables} /> : null;
}
