// The week's suggestions as the calendar shows and answers them.

import { useMemo, useState } from 'react';
import type { RefObject } from 'react';
import { useSuggestions } from './store';
import type { Days } from './store';
import { useToast } from '@/components/ui';

type Options = {
    owner: string;
    /** Null where there are no suggestions: on the platform. */
    days: Days | null;
    weekStart: string;
    weekEnd: string;
    today: string;
    /** Takes the focus when the block that had it is gone. */
    calendar: RefObject<HTMLElement | null>;
    undoMs: number;
};

export function useWeekSuggestions({ owner, days, weekStart, weekEnd, today, calendar, undoMs }: Options) {
    const toast = useToast();
    const drafted = useSuggestions(owner, days);
    // A suggestion lasts until the end of its day (BR-MEM-21).
    const suggestions = useMemo(
        () => drafted.suggestions.filter(({ dueOn }) => dueOn >= today && dueOn >= weekStart && dueOn <= weekEnd),
        [drafted.suggestions, today, weekStart, weekEnd],
    );
    const [openedId, setOpenedId] = useState<string | null>(null);

    function keepFocus() {
        setTimeout(() => {
            if ((document.activeElement ?? document.body) === document.body) calendar.current?.focus();
        }, 0);
    }

    function accept(ids: string[]) {
        void drafted.accept(ids).then((accepted) => {
            if (accepted === null) return;
            keepFocus();
            if (!accepted.ok) return toast.show({ message: accepted.message });
            const { changes, left } = accepted.value;
            if (left > 0) {
                toast.show({ message: `${left} could not be added. The time may be taken or past now.` });
            }
            if (changes.length === 0) return;
            toast.show({
                message: changes.length === 1 ? 'Added to your calendar' : `${changes.length} added to your calendar`,
                durationMs: undoMs,
                action: {
                    label: 'Undo',
                    onPress: () =>
                        void drafted.undo(changes).then((refused) => {
                            if (refused !== null) toast.show({ message: refused });
                        }),
                },
            });
        });
    }

    function dismiss(ids: string[]) {
        void drafted.dismiss(ids).then((outcome) => {
            if (outcome === null) return;
            keepFocus();
            if (!outcome.ok) toast.show({ message: outcome.message });
        });
    }

    return {
        suggestions,
        opened: suggestions.find(({ id }) => id === openedId) ?? null,
        open: (id: string) => setOpenedId(id),
        close: () => setOpenedId(null),
        accept,
        dismiss,
        busy: drafted.busy,
        failed: drafted.failed,
        retry: () => void drafted.retry().then(keepFocus),
    };
}
