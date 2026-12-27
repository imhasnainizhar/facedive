// The quiet line of a chat that led to a memory (BH-MEM-13).

import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/Button';
import { settledFocus, useSay } from './status';
import type { Remembered } from '@/types';

type Props = { memory: Remembered; onForget: (memory: Remembered) => Promise<void> };

export function MemoryLine({ memory, onForget }: Props) {
    const [busy, setBusy] = useState(false);
    const say = useSay();
    const line = useRef<HTMLParagraphElement>(null);
    const now = useRef(memory);
    useEffect(() => {
        now.current = memory;
    });

    async function forget(pressed: HTMLElement) {
        setBusy(true);
        await onForget(memory);
        setBusy(false);
        settledFocus(
            pressed,
            () => line.current,
            () => (now.current.forgotten ? 'Forgotten' : ''),
            say,
        );
    }

    return (
        <p
            ref={line}
            tabIndex={-1}
            className="flex flex-wrap items-center gap-x-1 text-small text-secondary outline-none focus-visible:outline-2 focus-visible:outline-accent-text"
        >
            {memory.forgotten ? (
                'Forgotten.'
            ) : (
                <>
                    <span className="min-w-0 break-words">Remembered: {memory.text}</span>
                    <Button
                        variant="text"
                        loading={busy}
                        aria-label={`Forget: ${memory.text}`}
                        onClick={(event) => void forget(event.currentTarget)}
                    >
                        Forget
                    </Button>
                </>
            )}
        </p>
    );
}
