import { router } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { PlanInfo } from '@/types';
import { afterCancel, arrived, forget, recall, returnOf } from './payment';
import type { Intent } from './payment';
import type { usePlan } from './usePlan';

/** The waits between one look and the next while a payment is not confirmed. After the last, the person asks. */
const WAITS = [3000, 6000, 12000];

/** `leaving`: back by the cancel address, while the server is asked whether something was paid all the same. */
export type Back =
    | { state: 'waiting'; kind: Intent['kind'] }
    | { state: 'leaving' | 'confirmed' | 'nothing' | 'unknown' }
    | null;

export function useReturn(
    owner: string,
    url: string,
    info: PlanInfo | null,
    refresh: ReturnType<typeof usePlan>['refresh'],
) {
    const [returned] = useState(() => returnOf(url));
    const [intent] = useState(() => recall(owner));
    const [back, setBack] = useState<Back>(() => {
        if (returned === 'cancelled') return { state: 'leaving' };
        if (returned !== 'done') return null;
        // Without the kept intent, a person who is on Pro has nothing to wait for that can be seen.
        if (intent === null && info?.plan === 'pro') return null;
        return { state: 'waiting', kind: intent?.kind ?? 'upgrade' };
    });
    const [checking, setChecking] = useState(false);
    const waiting = back?.state === 'waiting';

    async function check() {
        setChecking(true);
        const result = await refresh();
        setChecking(false);
        if (result?.ok && arrived(result.value, intent)) confirm();
    }

    function confirm() {
        forget();
        setBack({ state: 'confirmed' });
        // Drops the mark from the address and brings the plan everywhere else up to date.
        router.visit('/settings/plan', { replace: true, preserveState: true, preserveScroll: true });
    }

    useEffect(() => {
        if (returned !== 'cancelled') return;
        let stopped = false;
        const ask = async () => {
            const result = await refresh();
            if (stopped) return;
            // The address and the intent stay, so that loading the page again asks again.
            if (!result?.ok) return setBack({ state: 'unknown' });
            const state = afterCancel(result.value, intent);
            if (state === 'confirmed') return confirm();
            forget();
            setBack({ state });
            router.replace({ url: '/settings/plan', preserveState: true, preserveScroll: true });
        };
        void ask();
        return () => {
            stopped = true;
        };
    }, [returned]);

    useEffect(() => {
        if (!waiting) return;
        let timer: number | undefined;
        let stopped = false;
        // One after another, so a slow answer is not overtaken by the next question.
        const look = async (attempt: number) => {
            const result = await refresh();
            if (stopped) return;
            if (result?.ok && arrived(result.value, intent)) return confirm();
            const wait = WAITS[attempt];
            if (wait !== undefined) timer = window.setTimeout(() => void look(attempt + 1), wait);
        };
        void look(0);
        return () => {
            stopped = true;
            window.clearTimeout(timer);
        };
    }, [waiting]);

    // The news can be here before the first look: the page never says both "Pro" and "not confirmed".
    const here = waiting && info !== null && arrived(info, intent);
    const shown: Back = here ? { state: 'confirmed' } : back;

    return { back: shown, checking, check };
}
