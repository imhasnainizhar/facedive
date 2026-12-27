// Loading and changing what Settings > Memory shows.

import { router, usePage } from '@inertiajs/react';
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { RefObject } from 'react';
import { GONE, memoryApi } from './api';
import { draftsOf, NEW } from './drafts';
import type { MemoryValues } from './drafts';
import type { MemoryFormProps } from './MemoryForm';
import { loadMemorySettings, parseMemorySettings } from './settings';
import { agentOf } from '@/features/agent/store';
import { billingWall, useNeedsPro } from '@/features/billing/access';
import { useStatus } from '@/features/agent/status';
import { sameSession, sessionNow } from '@/features/runs/session';
import type { FieldErrors, Outcome } from '@/lib/http';
import type { MemorySettingsProps, SharedProps } from '@/types';

/** Must equal MOST_MEMORIES in src/memory/store.rs (BR-MEM-10). */
const MOST_MEMORIES = 200;

/**
 * What follows an action once the page shows it. `opens` names the button that takes the focus if the pressed one went
 * with the action; null sends the focus to the top of the pane whatever has it.
 */
type After = { opens: string | null; said: string };

type Refs = { pane: RefObject<HTMLElement | null>; top: RefObject<HTMLElement | null> };

export function useMemorySettings({ pane, top }: Refs) {
    const page = usePage<SharedProps>();
    const basic = useNeedsPro();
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
    const after = useRef<After | null>(null);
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

    // After every render and not on a timer: after a server's answer, a timer can fire before the page has changed.
    useEffect(() => {
        const next = after.current;
        if (next === null || missing) return;
        after.current = null;
        if (next.opens === null) top.current?.focus();
        else if (document.activeElement === null || document.activeElement === document.body) {
            const button = pane.current?.querySelector<HTMLElement>(`[data-opens="${next.opens}"]`);
            (button ?? top.current)?.focus();
        }
        if (next.said !== '') say(next.said);
    });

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

    /** The row after this one, or before it, to go on with once this one is deleted. */
    function neighbour(id: string): string | null {
        const rows = [...(pane.current?.querySelectorAll<HTMLElement>('[data-opens]') ?? [])]
            .map((button) => button.dataset.opens)
            .filter((each) => each !== NEW);
        const at = rows.indexOf(id);
        return rows[at + 1] ?? rows[at - 1] ?? null;
    }

    async function save(id: string, values: MemoryValues): Promise<FieldErrors | null> {
        const result = await answer(drafts.save(id, values));
        if (result === null) return null;
        if (!result.ok) {
            if (result.code === GONE && id !== NEW) {
                after.current = { opens: neighbour(id) ?? NEW, said: '' };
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
        after.current = { opens: id, said: id === NEW ? 'Memory added' : 'Memory saved' };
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
        return null;
    }

    async function remove(id: string) {
        setBusy(id);
        setProblem(null);
        const result = await answer(memoryApi.deleteMemory(id));
        if (result === null) return;
        setBusy(null);
        if (!result.ok && result.code !== GONE) return setProblem(result);
        after.current = { opens: neighbour(id) ?? NEW, said: 'Memory deleted' };
        without(id);
        drafts.forget(id);
        agentOf(owner).actions.memoryGone(id);
    }

    async function removeAll() {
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
        after.current = { opens: null, said: 'All memories deleted' };
        // Without an answer the pane loads again, and offers Try again.
        setData(fresh.ok ? fresh.body : null);
    }

    async function flip(which: 'learns' | 'uses', on: boolean) {
        setBusy(which);
        setProblem(null);
        const result = await answer(memoryApi.saveSwitches({ [which]: on }));
        if (result === null) return;
        setBusy(null);
        if (!result.ok) return setProblem(result);
        // Without Pro the switch goes once it is off, and the focus with it.
        if (basic) {
            after.current = {
                opens: which,
                said: which === 'learns' ? 'Learning turned off' : 'Memory use turned off',
            };
        }
        update((now) => ({ ...now, [which]: on }));
    }

    function formFor(id: string, initial: MemoryValues): MemoryFormProps {
        const values = typed.drafts[id] ?? initial;
        return {
            values,
            onChange: (next) => void drafts.write(id, next),
            onSave: () => save(id, values),
            onCancel: () => {
                after.current = { opens: id, said: '' };
                drafts.cancel(id);
            },
            autoFocus: pressed,
        };
    }

    return {
        data,
        failure,
        retry: () => {
            after.current = { opens: null, said: '' };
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
