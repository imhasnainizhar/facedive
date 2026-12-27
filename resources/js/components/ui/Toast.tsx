import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Icon } from './Icon';

export type ToastInput = {
    message: string;
    action?: { label: string; onPress: () => void };
    /** How long it stays; 5000 by default, and null stays until it is dismissed. */
    durationMs?: number | null;
};

type ToastItem = ToastInput & { id: number };
type ToastApi = { show: (toast: ToastInput) => number; dismiss: (id: number) => void; clear: () => void };

const DEFAULT_DURATION_MS = 5000;
const ToastContext = createContext<ToastApi | null>(null);

export function useToast(): ToastApi {
    const api = useContext(ToastContext);
    if (api === null) throw new Error('useToast needs a ToastProvider above it');
    return api;
}

/** Shows messages at the bottom of the screen, one stacked above the next. Hovering or focusing one holds it. */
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
    const api = useMemo(() => ({ show, dismiss, clear }), [show, dismiss, clear]);

    return (
        <ToastContext.Provider value={api}>
            {children}
            <div
                role="region"
                aria-label="Notifications"
                // With the phone's menu open they stand above its Settings row, and short enough to leave its other rows.
                className="pointer-events-none fixed inset-x-0 bottom-2 z-50 flex max-h-[calc(100dvh-1rem)] flex-col items-center gap-2 overflow-y-auto px-4 py-2 in-data-[side-menu=open]:bottom-14 in-data-[side-menu=open]:max-h-[40dvh]"
            >
                {toasts.map((toast) => (
                    <ToastCard key={toast.id} toast={toast} onDismiss={dismiss} />
                ))}
            </div>
        </ToastContext.Provider>
    );
}

function ToastCard({ toast, onDismiss }: { toast: ToastItem; onDismiss: (id: number) => void }) {
    const [held, setHeld] = useState(false);
    const { id, durationMs = DEFAULT_DURATION_MS } = toast;

    useEffect(() => {
        if (held || durationMs === null) return;
        const timer = window.setTimeout(() => onDismiss(id), durationMs);
        return () => window.clearTimeout(timer);
    }, [held, id, durationMs, onDismiss]);

    return (
        <div
            role="status"
            onMouseEnter={() => setHeld(true)}
            onMouseLeave={() => setHeld(false)}
            onFocus={() => setHeld(true)}
            onBlur={() => setHeld(false)}
            className="pointer-events-auto flex max-w-md shrink-0 items-center gap-3 rounded-panel bg-popover py-2 pl-4 pr-2 text-ui text-text shadow-float"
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
