import { usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { Integrations, SharedProps } from '@/types';
import { connectionsIn, loadConnections } from './api';

/** What the person has connected: what the page came with, else asked for once `enabled`. */
export function useConnections(enabled: boolean) {
    const page = usePage<SharedProps>();
    const version = page.version ?? null;
    const [value, setValue] = useState<Integrations | null>(() => connectionsIn(page.props));
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    const missing = value === null;

    useEffect(() => {
        if (!enabled || !missing) return;
        let current = true;
        void loadConnections(version).then((result) => {
            if (!current) return;
            if (result.ok) setValue(result.value);
            else setFailure(result.message);
        });
        return () => {
            current = false;
        };
    }, [enabled, missing, version, attempt]);

    function retry() {
        setFailure(null);
        setAttempt((count) => count + 1);
    }

    return { value, setValue, failure, retry };
}
