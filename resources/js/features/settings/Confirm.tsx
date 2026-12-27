// "Ask once, Keep it": the question a person answers before something is removed.

import { useEffect, useId, useRef, useState } from 'react';
import type { KeyboardEvent, MouseEvent, Ref, SyntheticEvent } from 'react';
import { Button } from '@/components/ui/Button';
import { cx } from '@/components/ui/cx';
import { settledFocus } from '@/features/agent/status';
import type { Say } from '@/features/agent/status';

/**
 * Whether the question is up. The focus goes to it when asked, and back to `home` when the person keeps the thing or the
 * question is closed and `home` is still there, as after a refusal.
 */
export function useConfirm(home: () => HTMLElement | null, say: Say) {
    const [asking, setAsking] = useState(false);
    const question = useRef<HTMLDivElement>(null);
    const closed = useRef(false);

    // After the render that brings `home` back, and only if the focus went with the question.
    useEffect(() => {
        if (asking || !closed.current) return;
        closed.current = false;
        if (document.activeElement === document.body) home()?.focus();
    }, [asking, home]);

    function close() {
        closed.current = true;
        setAsking(false);
    }

    function ask(event: MouseEvent<HTMLElement>) {
        setAsking(true);
        settledFocus(
            event.currentTarget,
            () => question.current,
            () => '',
            say,
        );
    }

    function keep(event: SyntheticEvent<HTMLElement>) {
        setAsking(false);
        settledFocus(event.currentTarget, home, () => '', say);
    }

    return { asking, question, ask, keep, close };
}

type Props = {
    ref: Ref<HTMLDivElement>;
    /** What a screen reader calls the question. */
    label: string;
    question: string;
    confirmLabel: string;
    /** The confirming button's name, where its words alone do not say what it removes. */
    confirmName?: string;
    keepLabel?: string;
    busy: boolean;
    onConfirm: (event: MouseEvent<HTMLElement>) => void;
    onKeep: (event: SyntheticEvent<HTMLElement>) => void;
    /** The buttons stay under the question, where the row is too narrow to hold both side by side. */
    stacked?: boolean;
    className?: string;
};

export function Confirm({
    ref,
    label,
    question,
    confirmLabel,
    confirmName,
    keepLabel = 'Keep it',
    busy,
    onConfirm,
    onKeep,
    stacked = false,
    className,
}: Props) {
    const id = useId();

    // Taken before the dialog around it hears of it: this Escape is for the question, the next one for the dialog.
    function escape(event: KeyboardEvent<HTMLElement>) {
        if (event.key !== 'Escape') return;
        event.preventDefault();
        event.stopPropagation();
        if (!busy) onKeep(event);
    }

    return (
        <div
            ref={ref}
            tabIndex={-1}
            role="group"
            aria-label={label}
            aria-describedby={id}
            onKeyDown={escape}
            className={cx(
                'flex flex-col gap-2 focus-visible:outline-2 focus-visible:outline-accent-text',
                stacked ? 'items-start' : 'sm:flex-row sm:items-center sm:gap-3',
                className,
            )}
        >
            <p id={id} className={cx('text-ui', !stacked && 'flex-1')}>
                {question}
            </p>
            <div className="flex gap-2">
                <Button loading={busy} aria-label={confirmName} onClick={onConfirm}>
                    {confirmLabel}
                </Button>
                <Button variant="text" disabled={busy} onClick={onKeep}>
                    {keepLabel}
                </Button>
            </div>
        </div>
    );
}
