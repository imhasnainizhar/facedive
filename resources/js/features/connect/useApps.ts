// The data of Settings > Connected apps: loaded, paged, and changed by what the person answers and disconnects.

import { router, usePage } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { Outcome } from '@/features/agent/api';
import { refreshRuns, reloadRunDetail } from '@/features/runs/store';
import type { AppSettingsProps, Change, Connection, SharedProps } from '@/types';
import { connectApi, parseAppSettings } from './api';
import { appendPage, settle } from './list';

/** An answer or Undo that did not get through, under the change it was about. */
export type Problem = { id: string; message: string };

export function useApps() {
    const page = usePage<SharedProps>();
    const version = page.version ?? null;
    const [apps, setApps] = useState<AppSettingsProps | null>(() => parseAppSettings({ props: page.props }));
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    const [refused, setRefused] = useState<Record<string, string>>({});
    const [problem, setProblem] = useState<Problem | null>(null);
    const [loadingMore, setLoadingMore] = useState(false);
    const [moreFailure, setMoreFailure] = useState<string | null>(null);
    const missing = apps === null;
    const waiting = apps?.asked.length;
    const shared = page.props.connections?.waiting;

    useEffect(() => {
        if (!missing) return;
        let current = true;
        void connectApi.loadApps(version).then((result) => {
            if (!current) return;
            if (result.ok) setApps(result.value);
            else setFailure(result.message);
        });
        return () => {
            current = false;
        };
    }, [missing, version, attempt]);

    // The mark in the sidebar counts what is listed here.
    useEffect(() => {
        if (waiting !== undefined && shared !== undefined && waiting !== shared) {
            router.replaceProp('connections', { waiting });
        }
    }, [waiting, shared]);

    function change(next: (current: AppSettingsProps) => AppSettingsProps) {
        setApps((current) => (current === null ? current : next(current)));
    }

    async function decide(decided: Change, ask: () => Promise<Outcome<Change>>): Promise<Outcome<Change>> {
        setProblem(null);
        const result = await ask();
        if (result.ok) {
            setRefused((current) => Object.fromEntries(Object.entries(current).filter(([id]) => id !== decided.id)));
            change((current) => ({ ...current, ...settle(current, result.value) }));
        } else if (result.status === 409) {
            setRefused((current) => ({ ...current, [decided.id]: result.message }));
            // Answered the other way elsewhere: the list shows what it is now.
            if (result.code === 'answered') {
                const fresh = await connectApi.loadApps(version);
                if (fresh.ok) setApps(fresh.value);
            }
        } else {
            setProblem({ id: decided.id, message: result.message });
        }
        return result;
    }

    /** How many runs each app has under way may have grown since the list was loaded. */
    async function recount() {
        const fresh = await connectApi.loadApps(version);
        if (fresh.ok) change((current) => ({ ...current, connections: fresh.value.connections }));
    }

    // A disconnected app's schedules are gone (BR-CON-23), so load them again.
    async function reloadReported({ name }: Connection) {
        const fresh = await connectApi.loadApps(version);
        change((current) => {
            if (fresh.ok) return { ...current, reported: fresh.value.reported };
            // Without an answer they go by name, unless another app is called the same.
            if (current.connections.some((each) => each.name === name)) return current;
            return { ...current, reported: current.reported.filter(({ app }) => app !== name) };
        });
        void refreshRuns();
    }

    function ended(connection: Connection) {
        change((current) => ({
            ...current,
            connections: current.connections.filter(({ id }) => id !== connection.id),
        }));
        void reloadReported(connection);
        reloadRunDetail();
    }

    /** The next page of changes; false when there is nothing new to say about it. */
    async function more(): Promise<boolean> {
        if (apps === null || apps.more === null || loadingMore) return false;
        setLoadingMore(true);
        setMoreFailure(null);
        const result = await connectApi.loadApps(version, apps.more);
        setLoadingMore(false);
        if (!result.ok) {
            setMoreFailure(result.message);
            return false;
        }
        const next = result.value;
        change((current) => {
            const asked = new Set(current.asked.map(({ id }) => id));
            return {
                ...current,
                changes: appendPage(
                    current.changes,
                    next.changes.filter(({ id }) => !asked.has(id)),
                ),
                more: next.more,
            };
        });
        return true;
    }

    function retry() {
        setFailure(null);
        setAttempt((count) => count + 1);
    }

    return { apps, failure, retry, refused, problem, decide, recount, ended, more, loadingMore, moreFailure };
}
