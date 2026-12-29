import { prefersReducedMotion } from '@/lib/motion';

const DIALOG_OPEN_MS = 450;

const TIMING: KeyframeAnimationOptions = {
    duration: DIALOG_OPEN_MS * 0.75,
    easing: 'cubic-bezier(0.7, 0, 0.84, 0)',
    fill: 'forwards',
};

/**
 * Plays the closing motion on an inert copy of a dialog that is being taken away, so the caller's state, the focus and
 * a dialog opened again straight away never wait for it. Call while the dialog's nodes still exist.
 */
export function playExit(backdrop: HTMLElement): void {
    if (prefersReducedMotion()) return;

    const copy = backdrop.cloneNode(true) as HTMLElement;
    const scrolled = Array.from(backdrop.querySelectorAll('*'), (element) => element.scrollTop);
    const copied = Array.from(copy.querySelectorAll<HTMLElement>('*'));
    // Nothing may find the copy by id, role or field name; a radio's name would even untick the one in a new dialog.
    for (const element of [copy, ...copied]) {
        for (const name of ['id', 'name', 'role', 'aria-modal', 'data-dialog']) element.removeAttribute(name);
    }
    copy.setAttribute('inert', '');
    copy.setAttribute('aria-hidden', 'true');

    // Later, and only if the dialog really went: React may run a cleanup and set the same dialog up again at once.
    queueMicrotask(() => {
        if (backdrop.isConnected) return;
        const panel = copy.firstElementChild as HTMLElement | null;
        copy.style.animation = 'none';
        // Under a dialog that has opened since.
        document.body.insertBefore(copy, document.querySelector('body > [data-dialog]'));
        copied.forEach((element, index) => {
            element.scrollTop = scrolled[index] ?? 0;
        });
        if (panel !== null) {
            panel.style.animation = 'none';
            panel.animate({ transform: 'translateY(12px) scale(0.98)' }, TIMING);
        }
        copy.animate({ opacity: 0 }, TIMING);
        // A timer, not the animation's end: a tab that draws no frames never reports one. The margin covers a late
        // first frame, and the copy is already invisible by then.
        window.setTimeout(() => copy.remove(), 400);
    });
}
