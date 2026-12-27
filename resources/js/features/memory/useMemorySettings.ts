// Loading and changing what Settings > Memory shows.

import { router, usePage } from '@inertiajs/react';
import { useEffect, useState, useSyncExternalStore } from 'react';
import type { RefObject } from 'react';
import { GONE, memoryApi } from './api';
import { draftsOf, NEW } from './drafts';
import type { MemoryValues } from './drafts';
import type { MemoryFormProps } from './MemoryForm';
import { loadMemorySettings, parseMemorySettings } from './settings';
import { agentOf } from '@/features/agent/store';
import { billingWall } from '@/features/billing/access';
import { settledFocus, useStatus } from '@/features/agent/status';
import { sameSession, sessionNow } from '@/features/runs/session';
import type { FieldErrors, Outcome } from '@/lib/http';
import type { MemorySettingsProps, SharedProps } from '@/types';

/** Must equal MOST_MEMORIES in src/memory/store.rs (BR-MEM-10). */
const MOST_MEMORIES = 200;

/** `top` takes the focus when the button that was pressed is gone. */
export function useMemorySettings(top: RefObject<HTMLElement | null>) {
    const page = usePage<SharedProps>();
    const owner = page.props.user?.id ?? '';
    const version = page.version ?? null;
    const [data, setData] = useState<MemorySettingsProps | null>(() => parseMemorySettings({ props: page.props }));
    const [failure, setFailure] = useState<string | null>(null);
    const [attempt, setAttempt] = useState(0);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<{ message: string; code: string | null } | null>(null);
    const [said, say] = useStatus();
    const drafts = draftsOf(owner);
    const typed = useSyncExternalStore(drafts.subscribe, drafts.read, drafts.read);
    /** Whether a form was opened here, as against one that came back with the section. */
    const [pressed, setPressed] = useState(false);
    const missing = data === null;
    const learns = data?.learns;
    const sharedLearns = page.props.agent?.learns;

    useEffect(() => {
        if (!missing) return;
        let current = true;
        void loadMemorySettings(version).then((result) => {
            if (!current) return;
            if (result.ok) setData(result.body);
            else setFailure(result.message);
        });
        return () => {
            current = false;
        };
    }, [missing, version, attempt]);

    // useOnlineBeat reads agent.learns from the shared props, which saving the switch here does not reload.
    useEffect(() => {
        // With no agent there is nothing to bring in line, and writing here would make one up.
        if (learns !== undefined && sharedLearns !== undefined && learns !== sharedLearns) {
            router.replaceProp('agent.learns', learns);
        }
    }, [learns, sharedLearns]);

    const update = (next: (now: MemorySettingsProps) => MemorySettingsProps) =>
        setData((now) => (now === null ? now : next(now)));
    const without = (id: string) =>
        update((now) => ({ ...now, memories: now.memories.filter((memory) => memory.id !== id) }));

    /** An answer that comes after the person signed out is nobody's. */
    async function answer<T>(sending: Promise<Outcome<T>>): Promise<Outcome<T> | null> {
        const session = sessionNow();
        const result = await sending;
        return sameSession(session) ? result : null;
    }

    function focusAfter(gone: HTMLElement, text: string) {
        settledFocus(
            gone,
            () => top.current,
            () => text,
            say,
        );
    }

    async function save(id: string, values: MemoryValues): Promise<FieldErrors | null> {
        const result = await answer(drafts.save(id, values));
        if (result === null) return null;
        if (!result.ok) {
            if (result.code === GONE && id !== NEW) {
                without(id);
                drafts.forget(id);
                setProblem(result);
                return null;
            }
            if (billingWall(result.code) !== null) {
                setProblem(result);
                // The form stays open with what was typed.
                return {};
            }
            return result.errors ?? { memory: result.message };
        }
        const memory = result.value;
        setProblem(null);
        // Also a new one may be listed already: it was stored by a send whose reply was lost.
        const listed = data?.memories.some((each) => each.id === memory.id) === true;
        // A full list dropped one to make room, and only the server knows which.
        if (!listed && (data?.memories.length ?? 0) >= MOST_MEMORIES) setData(null);
        else {
            update((now) => ({
                ...now,
                memories: listed
                    ? now.memories.map((each) => (each.id === memory.id ? memory : each))
                    : [memory, ...now.memories],
            }));
        }
        say(id === NEW ? 'Memory added' : 'Memory saved');
        return null;
    }

    async function remove(id: string, button: HTMLElement) {
        setBusy(id);
        setProblem(null);
        const result = await answer(memoryApi.deleteMemory(id));
        if (result === null) return;
        setBusy(null);
        if (!result.ok && result.code !== GONE) return setProblem(result);
        without(id);
        drafts.forget(id);
        agentOf(owner).actions.memoryGone(id);
        focusAfter(button, 'Memory deleted');
    }

    async function removeAll(button: HTMLElement) {
        setBusy('all');
        setProblem(null);
        const result = await answer(memoryApi.deleteAll());
        if (result === null) return;
        if (!result.ok) {
            setBusy(null);
            return setProblem(result);
        }
        drafts.forget(null);
        agentOf(owner).actions.memoryGone(null);
        // The hours online went too, and only the server knows which habits were counted from them.
        const session = sessionNow();
        const fresh = await loadMemorySettings(version);
        if (!sameSession(session)) return;
        setBusy(null);
        // Without an answer the pane loads again, and offers Try again.
        setData(fresh.ok ? fresh.body : null);
        focusAfter(button, 'All memories deleted');
    }

    async function flip(which: 'learns' | 'uses', on: boolean) {
        setBusy(which);
        setProblem(null);
        const result = await answer(memoryApi.saveSwitches({ [which]: on }));
        if (result === null) return;
        setBusy(null);
        if (!result.ok) return setProblem(result);
        update((now) => ({ ...now, [which]: on }));
    }

    function formFor(id: string, initial: MemoryValues): MemoryFormProps {
        const values = typed.drafts[id] ?? initial;
        return {
            values,
            onChange: (next) => void drafts.write(id, next),
            onSave: () => save(id, values),
            onCancel: () => drafts.cancel(id),
            autoFocus: pressed,
        };
    }

    return {
        data,
        failure,
        retry: () => {
            setFailure(null);
            setAttempt((count) => count + 1);
        },
        busy,
        problem,
        said,
        say,
        /** The id of the memory being edited, NEW for the form that adds one. */
        editing: typed.open,
        openForm(id: string) {
            setPressed(true);
            drafts.open(id);
        },
        formFor,
        remove,
        removeAll,
        flip,
    };
}
