import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { cx } from './cx';
import { Icon } from './Icon';

export type ToastInput = {
    message: string;
    action?: { label: string; onPress: () => void };
    /** How long it stays; 5000 by default, and null stays until it is dismissed. */
    durationMs?: number | null;
    /** Boxes on the screen it must not cover: it is shown at the top instead of over one of them. */
    clearOf?: readonly DOMRectReadOnly[];
};

type ToastItem = ToastInput & { id: number; top?: boolean };
type ToastApi = { show: (toast: ToastInput) => number; dismiss: (id: number) => void; clear: () => void };

/** How long a change is offered to be undone. */
export const UNDO_MS = 10_000;
const DEFAULT_DURATION_MS = 5000;
const STACK =
    'pointer-events-none fixed inset-x-0 z-50 flex max-h-[calc(100dvh-1rem)] flex-col items-center gap-2 overflow-y-auto px-4 py-2';
const ToastContext = createContext<ToastApi | null>(null);

export function useToast(): ToastApi {
    const api = useContext(ToastContext);
    if (api === null) throw new Error('useToast needs a ToastProvider above it');
    return api;
}

/**
 * Shows messages at the bottom of the screen, or at the top where one would cover what it is about, stacked one by the
 * next. Hovering or focusing one holds it.
 */
export function ToastProvider({ children }: { children: ReactNode }) {
    const [toasts, setToasts] = useState<readonly ToastItem[]>([]);
    const next = useRef(1);

    const dismiss = useCallback((id: number) => setToasts((all) => all.filter((toast) => toast.id !== id)), []);
    const show = useCallback((toast: ToastInput) => {
        const id = next.current++;
        setToasts((all) => [...all, { ...toast, id }]);
        return id;
    }, []);
    const clear = useCallback(() => setToasts([]), []);
    const raise = useCallback(
        (id: number) => setToasts((all) => all.map((toast) => (toast.id === id ? { ...toast, top: true } : toast))),
        [],
    );
    const api = useMemo(() => ({ show, dismiss, clear }), [show, dismiss, clear]);

    return (
        <ToastContext.Provider value={api}>
            {children}
            <div role="region" aria-label="Notifications">
                {[true, false].map((top) => (
                    <div
                        key={String(top)}
                        // With the phone's menu open the lower ones stand above its Settings row, and short enough to
                        // leave its other rows.
                        className={cx(
                            STACK,
                            top
                                ? 'top-2'
                                : 'bottom-2 in-data-[side-menu=open]:bottom-14 in-data-[side-menu=open]:max-h-[40dvh]',
                        )}
                    >
                        {toasts
                            .filter((toast) => (toast.top ?? false) === top)
                            .map((toast) => (
                                <ToastCard key={toast.id} toast={toast} onDismiss={dismiss} onRaise={raise} />
                            ))}
                    </div>
                ))}
            </div>
        </ToastContext.Provider>
    );
}

function ToastCard({
    toast,
    onDismiss,
    onRaise,
}: {
    toast: ToastItem;
    onDismiss: (id: number) => void;
    onRaise: (id: number) => void;
}) {
    const [held, setHeld] = useState(false);
    const card = useRef<HTMLDivElement>(null);
    const { id, durationMs = DEFAULT_DURATION_MS } = toast;

    useLayoutEffect(() => {
        const own = card.current?.getBoundingClientRect();
        if (own === undefined || toast.top === true) return;
        const covers = (box: DOMRectReadOnly) =>
            box.top < own.bottom && box.bottom > own.top && box.left < own.right && box.right > own.left;
        if (toast.clearOf?.some(covers) === true) onRaise(id);
    }, []);

    useEffect(() => {
        if (held || durationMs === null) return;
        const timer = window.setTimeout(() => onDismiss(id), durationMs);
        return () => window.clearTimeout(timer);
    }, [held, id, durationMs, onDismiss]);

    return (
        <div
            ref={card}
            role="status"
            onMouseEnter={() => setHeld(true)}
            onMouseLeave={() => setHeld(false)}
            onFocus={() => setHeld(true)}
            onBlur={() => setHeld(false)}
            className="pointer-events-auto flex max-w-md shrink-0 items-center gap-3 rounded-popover bg-popover py-2 pl-4 pr-2 text-ui text-text shadow-float motion-safe:animate-fade-in"
        >
            <span className="py-1">{toast.message}</span>
            {toast.action ? (
                <button
                    type="button"
                    onClick={() => {
                        toast.action?.onPress();
                        onDismiss(id);
                    }}
                    className="h-8 shrink-0 rounded-row px-2 font-medium text-accent-text hover:bg-hover active:bg-selected focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:min-h-11"
                >
                    {toast.action.label}
                </button>
            ) : null}
            <button
                type="button"
                aria-label="Dismiss"
                onClick={() => onDismiss(id)}
                className="grid h-8 w-8 shrink-0 place-items-center rounded-row text-secondary hover:bg-hover hover:text-text active:bg-selected focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:h-11 pointer-coarse:w-11"
            >
                <Icon name="x" size={14} />
            </button>
        </div>
    );
}
