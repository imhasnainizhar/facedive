import { useEffect, useRef } from 'react';
import type { KeyboardEvent } from 'react';
import { cx } from '@/components/ui/cx';
import { Confirm } from './Confirm';
import { CARD } from './kit';

export function UnsavedQuestion({ onKeep, onDiscard }: { onKeep: () => void; onDiscard: () => void }) {
    const question = useRef<HTMLDivElement>(null);

    // On a timer: a press on the backdrop moves the focus to the page after this has rendered.
    useEffect(() => {
        const timer = setTimeout(() => question.current?.focus(), 0);
        return () => clearTimeout(timer);
    }, []);

    // Kept from the dialog's focus trap, which would count the fields that are inert under the question.
    function tab(event: KeyboardEvent<HTMLDivElement>) {
        if (event.key !== 'Tab') return;
        event.preventDefault();
        event.stopPropagation();
        const buttons = Array.from(event.currentTarget.querySelectorAll('button'));
        const at = buttons.findIndex((button) => button === document.activeElement);
        const back = event.shiftKey ? (at < 0 ? 0 : at) - 1 : at + 1;
        buttons[(back + buttons.length) % buttons.length]?.focus();
    }

    return (
        <div
            onKeyDown={tab}
            onMouseDown={(event) => event.target === event.currentTarget && event.preventDefault()}
            className="absolute inset-0 z-30 grid place-items-center bg-black/60 p-4 motion-safe:animate-fade-in"
        >
            <div className={cx('w-full max-w-xs bg-popover p-4', CARD)}>
                <Confirm
                    ref={question}
                    label="Unsaved changes"
                    question="You have unsaved changes."
                    confirmLabel="Discard"
                    keepLabel="Keep editing"
                    busy={false}
                    onConfirm={onDiscard}
                    onKeep={onKeep}
                    stacked
                />
            </div>
        </div>
    );
}
