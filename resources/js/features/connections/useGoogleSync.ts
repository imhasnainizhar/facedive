// While a calendar with a Google connection is in front of the person, Facedive is asked to sync on opening and every
// minute (NF-GOO-09), and the week's events are read again once that sync has had time to run.

import { usePage } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { useToast } from '@/components/ui';
import { isEvent } from '@/features/calendar/api';
import { addDays } from '@/features/calendar/dates';
import type { IsoDate } from '@/features/calendar/dates';
import type { Store } from '@/features/calendar/store';
import { tick } from '@/features/calendar/visits';
import { instantAt } from '@/features/calendar/zone';
import { isRecord, send } from '@/lib/http';
import type { Event, SharedProps } from '@/types';
import { connectionsApi, loadConnections } from './api';

const EVERY_MS = 60_000;
/** The server's sync runs within 5 seconds of being asked, and needs a moment with Google. */
const SETTLE_MS = 8_000;

type Calendar = {
    weekStart: IsoDate;
    timeZone: string;
    events: readonly Event[];
    refreshEvents: Store['refreshEvents'];
    /** Whether the person this calendar is for has signed out or changed. */
    isClosed: Store['isClosed'];
};

export function useGoogleSync(calendar: Calendar): void {
    const page = usePage<SharedProps>();
    const paused = page.props.user?.plan === 'basic';
    const version = page.version ?? null;
    const toast = useToast();
    const [connected, setConnected] = useState(false);
    const latest = useRef(calendar);
    latest.current = calendar;

    useEffect(() => {
        if (paused) return;
        let current = true;
        void loadConnections(version).then((result) => {
            if (!current || !result.ok) return;
            const { email, trouble } = result.value.google;
            setConnected(email !== null && !trouble);
        });
        return () => {
            current = false;
        };
    }, [paused, version]);

    useEffect(() => {
        if (!connected) return;
        let current = true;
        let askedLast = -Infinity;
        let settling: number | undefined;

        async function readAgain() {
            const { weekStart, timeZone } = latest.current;
            const askedAt = tick();
            const headers: Record<string, string> = { 'X-Inertia': 'true' };
            if (version !== null) headers['X-Inertia-Version'] = version;
            const result = await send('GET', `/calendar?week=${weekStart}`, undefined, { headers });
            if (!current || !result.ok || !isRecord(result.value) || !isRecord(result.value.props)) return;
            const { events } = result.value.props;
            if (!Array.isArray(events) || !events.every(isEvent)) return;
            const midnight = (date: IsoDate) => instantAt({ date, minute: 0 }, timeZone);
            latest.current.refreshEvents(events, latest.current.events, {
                from: midnight(weekStart),
                to: midnight(addDays(weekStart, 7)),
                askedAt,
            });
        }

        async function ask() {
            if (document.visibilityState !== 'visible') return;
            askedLast = Date.now();
            const result = await connectionsApi.syncGoogle();
            if (!result.ok || latest.current.isClosed()) return;
            // The server says each sentence once: it is shown even when the calendar has gone meanwhile.
            for (const message of result.value) toast.show({ message, durationMs: null });
            if (!current) return;
            window.clearTimeout(settling);
            settling = window.setTimeout(() => void readAgain(), SETTLE_MS);
        }

        function seen() {
            if (Date.now() - askedLast >= EVERY_MS) void ask();
        }

        void ask();
        const timer = window.setInterval(() => void ask(), EVERY_MS);
        document.addEventListener('visibilitychange', seen);
        return () => {
            current = false;
            window.clearInterval(timer);
            window.clearTimeout(settling);
            document.removeEventListener('visibilitychange', seen);
        };
    }, [connected, version, toast]);
}
