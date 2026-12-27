// The open calendar and task list look again when the window gets the focus and every minute while they are visible,
// so what was added elsewhere shows, such as a task sent from Slack. A look waits while something is being typed,
// dragged or saved: it is skipped, and the next one comes soon enough.

import { usePage } from '@inertiajs/react';
import { useCallback, useEffect, useRef } from 'react';
import type { SharedProps } from '@/types';
import { fetchWeek } from './api';
import { addDays } from './dates';
import type { IsoDate } from './dates';
import type { Store } from './store';
import { tick } from './visits';
import { instantAt } from './zone';

const EVERY_MS = 60_000;
/** Inputs that are pressed, not typed into. */
const PRESSED_INPUTS: readonly string[] = ['button', 'checkbox', 'radio', 'submit', 'reset'];

type Focused = { tagName: string; type?: string; isContentEditable?: boolean };

type Busy = {
    /** An item's panel is open. */
    editing: boolean;
    focused: Focused | null;
    /** A mouse button or a finger is down: something may be being dragged. */
    pressed: boolean;
    /** A change, an Undo included, is still without its answer. */
    saving: boolean;
};

function takesText({ tagName, type, isContentEditable }: Focused): boolean {
    if (tagName === 'INPUT') return !PRESSED_INPUTS.includes(type ?? '');
    return tagName === 'TEXTAREA' || tagName === 'SELECT' || isContentEditable === true;
}

export function lookingAgainWaits({ editing, focused, pressed, saving }: Busy): boolean {
    return editing || pressed || saving || (focused !== null && takesText(focused));
}

type Calendar = Pick<Store, 'refreshEvents' | 'refreshTasks' | 'isSaving' | 'isClosed'> & {
    weekStart: IsoDate;
    timeZone: string;
    events: Parameters<Store['refreshEvents']>[1];
    tasks: Parameters<Store['refreshTasks']>[1];
    editing: boolean;
};

/** Returns the look itself, for whoever knows that something has just changed. */
export function useLookAgain(calendar: Calendar): () => Promise<void> {
    const version = usePage<SharedProps>().version ?? null;
    const latest = useRef(calendar);
    latest.current = calendar;
    const pressed = useRef(false);
    const shown = useRef(true);

    const look = useCallback(async () => {
        const waits = () =>
            lookingAgainWaits({
                editing: latest.current.editing,
                focused: document.activeElement instanceof HTMLElement ? document.activeElement : null,
                pressed: pressed.current,
                saving: latest.current.isSaving(),
            });
        if (document.visibilityState !== 'visible' || waits()) return;
        const { weekStart, timeZone } = latest.current;
        const askedAt = tick();
        const result = await fetchWeek(weekStart, version);
        // Something may have been taken up while the answer was on its way.
        if (!result.ok || !shown.current || latest.current.isClosed() || waits()) return;
        const { events, tasks, refreshEvents, refreshTasks } = latest.current;
        const midnight = (date: IsoDate) => instantAt({ date, minute: 0 }, timeZone);
        refreshEvents(result.value.events, events, {
            from: midnight(weekStart),
            to: midnight(addDays(weekStart, 7)),
            askedAt,
        });
        refreshTasks(result.value.tasks, tasks, { from: weekStart, to: addDays(weekStart, 6), askedAt });
    }, [version]);

    useEffect(() => {
        shown.current = true;
        const again = () => void look();
        const down = () => (pressed.current = true);
        // Also on losing the window: its release would never be heard.
        const up = () => (pressed.current = false);
        const ups = ['pointerup', 'pointercancel', 'blur'];
        window.addEventListener('pointerdown', down, true);
        for (const name of ups) window.addEventListener(name, up);
        window.addEventListener('focus', again);
        const timer = window.setInterval(again, EVERY_MS);
        return () => {
            shown.current = false;
            window.clearInterval(timer);
            window.removeEventListener('focus', again);
            window.removeEventListener('pointerdown', down, true);
            for (const name of ups) window.removeEventListener(name, up);
        };
    }, [look]);

    return look;
}
