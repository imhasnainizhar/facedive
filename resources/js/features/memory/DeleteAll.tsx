import { useRef, useState } from 'react';
import { settledFocus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';
import { Button } from '@/components/ui/Button';

type Props = { busy: boolean; onDelete: (pressed: HTMLElement) => Promise<void>; say: Say };

export function DeleteAll({ busy, onDelete, say }: Props) {
    const [asking, setAsking] = useState(false);
    const question = useRef<HTMLDivElement>(null);

    async function removeAll(pressed: HTMLElement) {
        await onDelete(pressed);
        setAsking(false);
    }

    if (!asking) {
        return (
            <div className="mt-6">
                <Button
                    onClick={(event) => {
                        setAsking(true);
                        settledFocus(
                            event.currentTarget,
                            () => question.current,
                            () => '',
                            say,
                        );
                    }}
                >
                    Delete all memories
                </Button>
            </div>
        );
    }

    return (
        <div
            ref={question}
            tabIndex={-1}
            role="group"
            aria-label="Delete all memories?"
            className="mt-6 flex flex-col gap-2 outline-none focus-visible:outline-2 focus-visible:outline-accent-text sm:flex-row sm:items-center sm:gap-3"
        >
            <p className="flex-1 text-ui">
                Delete all preferences, episodes and the hours you were online? This cannot be undone.
            </p>
            <div className="flex gap-2">
                <Button loading={busy} onClick={(event) => void removeAll(event.currentTarget)}>
                    Delete all
                </Button>
                <Button variant="text" disabled={busy} onClick={() => setAsking(false)}>
                    Keep them
                </Button>
            </div>
        </div>
    );
}
