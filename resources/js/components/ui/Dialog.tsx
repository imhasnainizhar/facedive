import { useEffect, useLayoutEffect, useRef, useSyncExternalStore } from 'react';
import type { ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { cx } from './cx';
import { playExit } from './dialogExit';
import { Icon } from './Icon';
import { useFocusTrap } from './useFocusTrap';

type Props = {
    open: boolean;
    onClose: () => void;
    /** The dialog's name for screen readers; shown as a heading unless `showTitle` is false. */
    title: string;
    showTitle?: boolean;
    children: ReactNode;
    /** `sm` suits a short form; `lg` is a wide panel with room for a menu beside its content. */
    size?: 'sm' | 'lg';
};

const SIZES = {
    sm: 'rounded-t-card sm:max-w-md',
    lg: 'h-full sm:h-[min(680px,100%)] sm:max-w-[960px]',
} as const;

const subscribeNever = () => () => {};

/** True once the page is in a browser; the portal needs `document`. */
function useIsBrowser(): boolean {
    return useSyncExternalStore(
        subscribeNever,
        () => true,
        () => false,
    );
}

/** A modal dialog: focus stays inside it, Escape and a click on the backdrop close it, the page behind does not scroll. */
export function Dialog({ open, onClose, title, showTitle = true, children, size = 'sm' }: Props) {
    const backdrop = useRef<HTMLDivElement>(null);
    const panel = useRef<HTMLDivElement>(null);
    const browser = useIsBrowser();
    const active = open && browser;

    useFocusTrap(panel, active);

    useLayoutEffect(() => {
        const node = backdrop.current;
        if (!active || node === null) return;
        return () => playExit(node);
    }, [active]);

    useEffect(() => {
        if (!active) return;
        const previous = document.body.style.overflow;
        document.body.style.overflow = 'hidden';

        function onKeyDown(event: KeyboardEvent) {
            if (event.key === 'Escape') {
                // Other listeners on `document` still run; the item panel under a dialog skips a key that is handled.
                event.preventDefault();
                event.stopPropagation();
                onClose();
            }
        }

        document.addEventListener('keydown', onKeyDown);
        return () => {
            document.body.style.overflow = previous;
            document.removeEventListener('keydown', onKeyDown);
        };
    }, [active, onClose]);

    if (!active) return null;

    return createPortal(
        <div
            ref={backdrop}
            data-dialog
            className="fixed inset-0 z-40 flex items-end justify-center bg-black/60 motion-safe:animate-fade-in sm:items-center sm:p-6"
            onMouseDown={(event) => {
                if (event.target === event.currentTarget) onClose();
            }}
        >
            <div
                ref={panel}
                role="dialog"
                aria-modal="true"
                aria-label={title}
                tabIndex={-1}
                className={cx(
                    'relative flex max-h-full w-full flex-col overflow-hidden bg-popover text-text shadow-float outline-none motion-safe:animate-dialog-in sm:rounded-card',
                    SIZES[size],
                )}
            >
                {showTitle ? (
                    <div className="flex h-12 shrink-0 items-center justify-between pl-5 pr-3">
                        <h2 className="text-body font-semibold">{title}</h2>
                        <CloseButton onClose={onClose} />
                    </div>
                ) : null}
                {children}
            </div>
        </div>,
        document.body,
    );
}

export function CloseButton({ onClose, className }: { onClose: () => void; className?: string }) {
    return (
        <button
            type="button"
            aria-label="Close"
            onClick={onClose}
            className={cx(
                'grid h-8 w-8 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text active:bg-selected pointer-coarse:h-11 pointer-coarse:w-11',
                'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                className,
            )}
        >
            <Icon name="x" size={16} />
        </button>
    );
}
