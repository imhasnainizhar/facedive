import type { SVGProps } from 'react';

// Icons the shared kit does not have, drawn the same way: 24x24 strokes, decorative.
const PATHS = {
    clock: 'M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17ZM12 7.5V12l3 2',
    hourglass: 'M7 3h10M7 21h10M8 3c0 5 8 5 8 9s-8 4-8 9M16 3c0 5-8 5-8 9s8 4 8 9',
    tag: 'M3 12V4h8l10 10-8 8ZM7.5 8.5h.01',
    status: 'M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17ZM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z',
} as const;

export type PropertyIcon = keyof typeof PATHS;

export function PropIcon({
    name,
    size = 16,
    ...props
}: Omit<SVGProps<SVGSVGElement>, 'name'> & { name: PropertyIcon; size?: number }) {
    return (
        <svg
            width={size}
            height={size}
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth={1.8}
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
            focusable="false"
            {...props}
        >
            <path d={PATHS[name]} />
        </svg>
    );
}
