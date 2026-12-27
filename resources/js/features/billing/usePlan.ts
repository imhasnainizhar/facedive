import { useEffect, useRef, useState } from 'react';
import type { Outcome } from '@/lib/http';
import type { PlanInfo } from '@/types';
import { billingApi, isPlanInfo } from './api';

/** The plan as the server has it. An answer to an earlier question never replaces the answer to a later one. */
export function usePlan(version: string | null, initial: unknown) {
    const [info, setInfo] = useState<PlanInfo | null>(() => (isPlanInfo(initial) ? initial : null));
    const [failure, setFailure] = useState<string | null>(null);
    const asked = useRef(0);
    const shown = useRef(0);
    const alive = useRef(true);

    useEffect(() => {
        alive.current = true;
        return () => {
            alive.current = false;
        };
    }, []);

    /** `null` when the answer is late: the pane is gone, or a later question was answered already. */
    async function ask(question: () => Promise<Outcome<PlanInfo>>): Promise<Outcome<PlanInfo> | null> {
        const ticket = ++asked.current;
        const result = await question();
        if (!alive.current || ticket < shown.current) return null;
        if (result.ok) {
            shown.current = ticket;
            setInfo(result.value);
            setFailure(null);
        } else setFailure(result.message);
        return result;
    }

    const load = () => ask(() => billingApi.load(version));

    useEffect(() => {
        void load();
    }, [version]);

    return { info, failure, load, refresh: () => ask(() => billingApi.refresh()), alive };
}
