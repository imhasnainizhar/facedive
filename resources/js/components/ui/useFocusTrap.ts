import { useEffect } from 'react';
import type { RefObject } from 'react';

const FOCUSABLE =
    'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

function focusableIn(root: HTMLElement): HTMLElement[] {
    return Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((element) => element.offsetParent !== null);
}

/**
 * Keeps Tab and Shift+Tab inside `ref` while `active`, moves focus in when it starts, and gives it back to
 * whatever had it before when it ends.
 */
export function useFocusTrap(ref: RefObject<HTMLElement | null>, active: boolean): void {
    useEffect(() => {
        const root = ref.current;
        if (!active || root === null) return;

        const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        if (!root.contains(document.activeElement)) {
            (focusableIn(root)[0] ?? root).focus();
        }

        function onKeyDown(event: KeyboardEvent) {
            if (event.key !== 'Tab' || root === null) return;
            const items = focusableIn(root);
            const first = items[0];
            const last = items[items.length - 1];
            if (first === undefined || last === undefined) {
                event.preventDefault();
                return;
            }
            if (event.shiftKey && (document.activeElement === first || !root.contains(document.activeElement))) {
                event.preventDefault();
                last.focus();
            } else if (!event.shiftKey && (document.activeElement === last || !root.contains(document.activeElement))) {
                event.preventDefault();
                first.focus();
            }
        }

        document.addEventListener('keydown', onKeyDown);
        return () => {
            document.removeEventListener('keydown', onKeyDown);
            if (before !== null && before.isConnected) before.focus();
        };
    }, [ref, active]);
}
