import { useEffect, useRef, useState } from 'react';
import { newKey } from '@/features/calendar/form';
import { mayBeStored } from '@/lib/http';
import type { Outcome } from '@/lib/http';

export type Paying = 'upgrade' | 'credits' | 'portal';
export type Pay = ReturnType<typeof usePay>['pay'];

/** One way to the payment page at a time. After an answer with an address the buttons stay busy until the page is left. */
export function usePay(alive: { readonly current: boolean }, onRefused: (code: string | null) => void) {
    const [paying, setPaying] = useState<Paying | null>(null);
    const [error, setError] = useState<string | null>(null);
    const held = useRef(false);
    const keys = useRef(new Map<string, string>());

    useEffect(() => {
        // Back from the payment page can bring this one back as it was left.
        const restored = (event: PageTransitionEvent) => {
            if (!event.persisted) return;
            held.current = false;
            setPaying(null);
        };
        window.addEventListener('pageshow', restored);
        return () => window.removeEventListener('pageshow', restored);
    }, []);

    async function pay(what: Paying, name: string, ask: (key: string) => Promise<Outcome<string>>, going?: () => void) {
        if (held.current) return;
        held.current = true;
        setPaying(what);
        setError(null);
        // A key is sent again only while it is unknown whether the server kept it.
        const key = keys.current.get(name) ?? newKey();
        keys.current.set(name, key);
        const result = await ask(key);
        if (!alive.current) return;
        if (result.ok) {
            keys.current.delete(name);
            going?.();
            window.location.assign(result.value);
            return;
        }
        if (!mayBeStored(result)) keys.current.delete(name);
        held.current = false;
        setPaying(null);
        setError(result.message);
        onRefused(result.code);
    }

    return { paying, error, pay };
}
