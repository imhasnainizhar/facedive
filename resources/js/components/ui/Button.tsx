import type { ComponentProps } from 'react';

type Variant = 'primary' | 'plain';

const variants: Record<Variant, string> = {
    // One filled button per view, and it is the only place the accent fills a surface.
    primary: 'bg-accent-fill text-white hover:brightness-110',
    plain: 'text-text hover:bg-hover',
};

export function Button({
    variant = 'plain',
    className = '',
    ...props
}: ComponentProps<'button'> & { variant?: Variant }) {
    return (
        <button
            type="button"
            className={`inline-flex h-8 items-center justify-center rounded-row px-3 text-ui font-medium focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text ${variants[variant]} ${className}`}
            {...props}
        />
    );
}
