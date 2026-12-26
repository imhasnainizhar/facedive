import { useId } from 'react';
import type { ComponentProps, ReactNode } from 'react';
import { cx } from './cx';

export const FIELD_CLASSES = [
    'w-full rounded-row border bg-page px-3 text-ui text-text placeholder:text-secondary',
    'h-9 pointer-coarse:h-11 border-field hover:border-white/[.55]',
    'focus-visible:border-accent-text focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent-text',
    'disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:border-field',
    'aria-invalid:border-danger-line aria-invalid:focus-visible:border-danger-line aria-invalid:focus-visible:outline-danger-line',
].join(' ');

type Props = Omit<ComponentProps<'input'>, 'id'> & {
    label: string;
    /** The first message for this field; shown beside it and announced with it. */
    error?: string | undefined;
    hint?: ReactNode;
};

/** A labelled input. The label is real text, never a placeholder. */
export function TextField({ label, error, hint, className, ...props }: Props) {
    const id = useId();
    const errorId = `${id}-error`;
    const hintId = `${id}-hint`;
    const showHint = hint && !error;
    const describedBy = [error ? errorId : null, showHint ? hintId : null].filter(Boolean).join(' ') || undefined;

    return (
        <div className={cx('flex flex-col gap-1.5', className)}>
            <label htmlFor={id} className="text-ui font-medium text-text">
                {label}
            </label>
            <input
                id={id}
                {...props}
                aria-invalid={error ? true : undefined}
                aria-describedby={describedBy}
                className={FIELD_CLASSES}
            />
            {showHint ? (
                <p id={hintId} className="text-small text-secondary">
                    {hint}
                </p>
            ) : null}
            {error ? (
                <p id={errorId} className="text-small text-danger">
                    {error}
                </p>
            ) : null}
        </div>
    );
}
