import { useId } from 'react';
import type { ReactNode } from 'react';
import { Icon } from '@/components/ui/Icon';
import { cx } from '@/components/ui/cx';

export const FOCUS_RING =
    'focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-accent-text';
export const CARD = 'rounded-card bg-card shadow-raised';
export const SETTING_ROW = 'grid gap-2 py-4 sm:grid-cols-[180px_minmax(0,1fr)] sm:gap-4';

type CardProps = {
    title?: string;
    note?: ReactNode;
    children: ReactNode;
    id?: string;
    refocusWhenEmptied?: boolean;
    className?: string;
};

export function Card({ title, note, children, id, refocusWhenEmptied = false, className }: CardProps) {
    const own = useId();
    const headingId = id ?? own;

    return (
        <section
            aria-labelledby={title === undefined ? undefined : headingId}
            tabIndex={refocusWhenEmptied ? -1 : undefined}
            className={cx('mt-4 px-4 py-1 sm:px-5', CARD, refocusWhenEmptied && FOCUS_RING, className)}
        >
            {title === undefined ? null : (
                <div className="pb-1 pt-3">
                    <h3 id={headingId} className="text-body font-semibold">
                        {title}
                    </h3>
                    {note === undefined ? null : <p className="mt-0.5 text-small text-secondary">{note}</p>}
                </div>
            )}
            <div className="divide-y divide-hairline">{children}</div>
        </section>
    );
}

export function RowText({ label, help, id }: { label: string; help?: ReactNode; id?: string }) {
    return (
        <div className="sm:pt-1.5">
            <div id={id} className="text-ui font-medium">
                {label}
            </div>
            {help === undefined ? null : <div className="mt-0.5 text-small text-secondary">{help}</div>}
        </div>
    );
}

const TONES = {
    good: 'bg-tint-green',
    idle: 'bg-tint-grey',
    paused: 'bg-tint-yellow',
    attention: 'bg-tint-orange',
} as const;

export type Tone = keyof typeof TONES;

export function Chip({ tone, children }: { tone: Tone; children: ReactNode }) {
    return (
        <span
            className={cx(
                'inline-flex flex-none items-center rounded-tag px-2 py-0.5 text-small font-medium text-text',
                TONES[tone],
            )}
        >
            {children}
        </span>
    );
}

/** Stays in the page while empty, so a screen reader hears the word arrive. */
export function SavedMark({ shown }: { shown: boolean }) {
    return (
        <span role="status" className="inline-flex items-center gap-1.5 text-small text-secondary">
            {shown ? (
                <>
                    <Icon name="check" size={14} />
                    Saved
                </>
            ) : null}
        </span>
    );
}

export function SaveBar({ children }: { children: ReactNode }) {
    return (
        <div className="sticky bottom-0 z-10 mt-3 flex flex-wrap items-center justify-end gap-3 rounded-popover bg-popover px-4 py-3 shadow-float">
            {children}
        </div>
    );
}
