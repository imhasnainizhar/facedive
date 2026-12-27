// While a calendar with a Google connection is in front of the person, Facedive is asked to sync on opening and every
// 40 seconds, so a change made in Google shows within a minute (NF-GOO-09): the page looks again once that sync has
// had time to run.

import { usePage } from '@inertiajs/react';
import { useEffect, useRef } from 'react';
import { useToast } from '@/components/ui';
import { connectionsApi } from '@/features/connections/api';
import { useConnections } from '@/features/connections/useConnections';
import type { SharedProps } from '@/types';
import type { Store } from './store';

const EVERY_MS = 40_000;
/** Time for the server's sync to start and finish. A busy one may take longer. */
const SETTLE_MS = 8_000;

export function useGoogleSync(lookAgain: () => Promise<void>, isClosed: Store['isClosed']): void {
    const paused = usePage<SharedProps>().props.user?.plan === 'basic';
    const google = useConnections(!paused).value?.google;
    const connected = !paused && google !== undefined && google.email !== null && !google.trouble;
    const toast = useToast();
    const latest = useRef({ lookAgain, isClosed });
    latest.current = { lookAgain, isClosed };

    useEffect(() => {
        if (!connected) return;
        let current = true;
        let askedLast = -Infinity;
        let settling: number | undefined;

        async function ask() {
            if (document.visibilityState !== 'visible') return;
            askedLast = Date.now();
            const result = await connectionsApi.syncGoogle();
            if (!result.ok || latest.current.isClosed()) return;
            // The server says each sentence once: it is shown even when the calendar has gone meanwhile.
            for (const message of result.value) toast.show({ message, durationMs: null });
            if (!current) return;
            window.clearTimeout(settling);
            settling = window.setTimeout(() => void latest.current.lookAgain(), SETTLE_MS);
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
    }, [connected, toast]);
}
