// A drop is saved like a change from the panel, so the list, Undo and a refusal behave the same (BH-CAL-14).

import { useEffect, useRef } from 'react';
import { useToast } from '@/components/ui';
import { UNDO_MS } from '@/components/ui/Toast';
import { CHANGED_IN_GOOGLE } from './api';
import type { Outcome } from './api';
import type { CalendarData } from './data';
import { holds, subjectIn, subjectOf, whenOf } from './drag';
import type { Drop, Grab } from './drag';
import { changed, seenOf } from './form';
import { NOT_SENT } from './store';

type Data = Pick<CalendarData, 'update' | 'find' | 'isGone' | 'realId'>;
type Offer = { drop: Drop; shown: number };

const reversed = (drop: Drop): Drop =>
    drop.kind === 'task'
        ? { kind: 'task', was: drop.now, now: drop.was }
        : { kind: 'event', was: drop.now, now: drop.was };

export function useDropSave(data: Data, timeZone: string) {
    const toast = useToast();
    const latest = useRef(data);
    latest.current = data;
    const offers = useRef(new Set<Offer>());
    /** By the server's id, which a new item gets while it may already have been dragged. */
    const isItem = (id: string, other: string) => latest.current.realId(id) === latest.current.realId(other);

    function save({ kind, was, now }: Drop): Promise<Outcome> {
        const { update } = latest.current;
        return kind === 'task'
            ? update('task', now.id, changed(was, now), undefined, true)
            : update('event', now.id, changed(was, now), seenOf(was, changed(was, now)), true);
    }

    function report(outcome: Outcome) {
        if (outcome.ok || outcome === NOT_SENT) return;
        // Here nothing was opened, so the panel's words would not fit.
        const message =
            outcome.code === CHANGED_IN_GOOGLE
                ? 'This event was changed in Google. The newer version is shown now.'
                : outcome.message;
        toast.show({ message, durationMs: UNDO_MS });
    }

    function withdraw(offer: Offer) {
        offers.current.delete(offer);
        toast.dismiss(offer.shown);
    }

    /** Whether something else has changed the item since, which its Undo would write over. */
    function overtaken({ drop }: Offer): boolean {
        const { find, isGone } = latest.current;
        const { kind, now } = drop;
        // Not found is another week being shown, which changes nothing.
        const current = subjectOf({ kind, id: now.id }, find);
        return isGone(kind, now.id) || (current !== null && !holds(current, drop));
    }

    useEffect(() => {
        for (const offer of offers.current) if (overtaken(offer)) withdraw(offer);
    });
    // Away from the calendar a later change would go unnoticed.
    useEffect(() => () => offers.current.forEach(({ shown }) => toast.dismiss(shown)), [toast]);

    return function drop(change: Drop, mode: Grab['mode'], clearOf: readonly DOMRectReadOnly[]) {
        const { id, title } = change.now;
        for (const offer of offers.current) if (isItem(offer.drop.now.id, id)) withdraw(offer);
        const verb = mode === 'move' ? 'Moved' : 'Resized';
        const shown = toast.show({
            message: `${verb} \u201c${title}\u201d: ${whenOf(subjectIn(change, 'now'), timeZone)}`,
            durationMs: UNDO_MS,
            clearOf,
            action: {
                label: 'Undo',
                onPress: () => {
                    if (!overtaken(offer)) void save(reversed(change)).then(report);
                },
            },
        });
        const offer: Offer = { drop: change, shown };
        offers.current.add(offer);
        void save(change).then((outcome) => {
            if (outcome.ok) return;
            withdraw(offer);
            report(outcome);
        });
    };
}
