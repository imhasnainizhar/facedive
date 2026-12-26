// One load of GET /agent/models, shared by every model picker on the page (docs/architecture/agent.md).
import { usePage } from '@inertiajs/react';
import { useEffect, useSyncExternalStore } from 'react';
import { send, isRecord } from '@/lib/http';
import { isModel, isProvider } from './api';
import type { Model, Provider, SharedProps } from '@/types';

export type FailedProvider = { provider: Provider; message: string };
export type ModelList = {
    models: Model[];
    failed: FailedProvider[];
    loading: boolean;
    /** True when the list itself could not be fetched, as opposed to one provider failing. */
    unreachable: boolean;
};

const EMPTY: ModelList = { models: [], failed: [], loading: false, unreachable: false };

let owner: string | null = null;
let snapshot: ModelList = EMPTY;
let loaded = false;
let inFlight: Promise<void> | null = null;
let generation = 0;
const listeners = new Set<() => void>();

function publish(next: ModelList) {
    snapshot = next;
    for (const listener of listeners) listener();
}

function parse(body: unknown): { models: Model[]; failed: FailedProvider[] } | null {
    if (!isRecord(body) || !Array.isArray(body.models) || !body.models.every(isModel) || !Array.isArray(body.failed)) {
        return null;
    }
    const failed: FailedProvider[] = [];
    for (const entry of body.failed) {
        if (!isRecord(entry) || !isProvider(entry.provider) || typeof entry.message !== 'string') return null;
        failed.push({ provider: entry.provider, message: entry.message });
    }
    return { models: body.models, failed };
}

/** Forget everything, for another person or after a sign-out. */
export function resetModels() {
    generation += 1;
    owner = null;
    loaded = false;
    inFlight = null;
    publish(EMPTY);
}

/** Ask again, for instance after a key was saved or removed. Calls that overlap share one request. */
export function loadModels({ force = false }: { force?: boolean } = {}): Promise<void> {
    if (inFlight !== null) return inFlight;
    if (loaded && !force) return Promise.resolve();

    const mine = generation;
    publish({ ...snapshot, loading: true });
    const request = (async () => {
        const result = await send('GET', '/agent/models');
        const parsed = result.ok ? parse(result.value) : null;
        if (mine !== generation) return;
        inFlight = null;
        // A list that could not be had is not remembered: the next ask goes to the server again.
        loaded = parsed !== null;
        publish(parsed === null ? { ...EMPTY, unreachable: true } : { ...parsed, loading: false, unreachable: false });
    })();
    inFlight = request;
    return request;
}

function subscribe(listener: () => void) {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

/** The shared list, loaded on first use. A different signed-in person starts from nothing. */
export function useModels(): ModelList & { reload: () => Promise<void> } {
    const id = usePage<SharedProps>().props.user?.id ?? null;
    const list = useSyncExternalStore(subscribe, () => snapshot);

    useEffect(() => {
        if (owner !== id) {
            if (owner !== null) resetModels();
            owner = id;
        }
        if (id !== null) void loadModels();
    }, [id]);

    return { ...list, reload: () => loadModels({ force: true }) };
}
