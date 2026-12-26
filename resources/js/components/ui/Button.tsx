import type { ComponentProps } from 'react';
import { cx } from './cx';
import { Spinner } from './Spinner';

export type ButtonVariant = 'primary' | 'quiet' | 'text';
export type ButtonSize = 'md' | 'lg';

const VARIANTS: Record<ButtonVariant, string> = {
    // One filled button per view, and the only place the accent fills a surface.
    primary: 'bg-accent-fill text-white hover:brightness-110 active:brightness-90',
    quiet: 'bg-selected text-text hover:bg-white/[.13] active:bg-white/[.18]',
    text: 'text-text hover:bg-hover active:bg-selected',
};

const SIZES: Record<ButtonSize, string> = {
    md: 'h-8 px-3 text-ui',
    lg: 'h-11 px-5 text-body',
};

/** The classes of a button, for a link that must look like one. */
export function buttonClasses({ variant, size = 'md' }: { variant: ButtonVariant; size?: ButtonSize }): string {
    return cx(
        'inline-flex shrink-0 select-none items-center justify-center gap-2 whitespace-nowrap rounded-row font-medium',
        'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
        'disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 pointer-coarse:min-h-11',
        SIZES[size],
        VARIANTS[variant],
    );
}

type Props = ComponentProps<'button'> & { variant?: ButtonVariant; size?: ButtonSize; loading?: boolean };

export function Button({
    variant = 'quiet',
    size = 'md',
    loading = false,
    disabled,
    className,
    children,
    ...props
}: Props) {
    const inactive = disabled === true || loading;

    return (
        <button
            type="button"
            {...props}
            disabled={disabled}
            aria-disabled={inactive || undefined}
            aria-busy={loading || undefined}
            onClick={inactive ? (event) => event.preventDefault() : props.onClick}
            className={cx(buttonClasses({ variant, size }), className)}
        >
            {loading ? <Spinner /> : null}
            {children}
        </button>
    );
}
