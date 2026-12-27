import { useEffect, useRef } from 'react';
import { Button } from '@/components/ui';
import { clock, MINUTES_PER_DAY, shortDate } from '@/features/calendar/dates';
import { PanelShell } from '@/features/calendar/ItemPanel';
import type { Suggestion } from '@/types';

type Props = {
    suggestions: readonly Suggestion[];
    busy: ReadonlySet<string>;
    onAccept: (ids: string[]) => void;
    onDismiss: (ids: string[]) => void;
    onClose: () => void;
};

/** Every suggestion of the week by day, for a screen that shows one day at a time: nobody accepts what they cannot see. */
export function SuggestionList({ suggestions, busy, onAccept, onDismiss, onClose }: Props) {
    const ordered = [...suggestions].sort((a, b) => a.dueOn.localeCompare(b.dueOn) || a.startMinute - b.startMinute);
    const days = [...new Set(ordered.map(({ dueOn }) => dueOn))];
    const list = useRef<HTMLDivElement>(null);
    /** The place of the row that was answered, where the focus goes once that row has gone. */
    const answered = useRef<number | null>(null);

    useEffect(() => {
        if (answered.current === null || document.activeElement !== document.body) return;
        const rows = list.current?.querySelectorAll<HTMLElement>('[data-accept]') ?? [];
        rows[Math.min(answered.current, rows.length - 1)]?.focus();
    }, [suggestions, busy]);

    function answer(id: string, send: (ids: string[]) => void) {
        answered.current = ordered.findIndex((each) => each.id === id);
        send([id]);
    }

    return (
        <PanelShell label="Suggestions" onClose={onClose}>
            <div ref={list} className="flex min-h-0 flex-1 flex-col overflow-y-auto px-5 pb-5">
                {days.map((day) => (
                    <section key={day} aria-label={shortDate(day)}>
                        <h3 className="mt-3 text-body font-semibold">{shortDate(day)}</h3>
                        <ul className="border-t border-hairline">
                            {ordered
                                .filter(({ dueOn }) => dueOn === day)
                                .map(({ id, title, startMinute, durationMinutes, why }) => {
                                    const end = Math.min(MINUTES_PER_DAY, startMinute + durationMinutes);
                                    const which = `${title}, ${shortDate(day)} ${clock(startMinute)}`;

                                    return (
                                        <li key={id} className="border-b border-hairline py-3">
                                            <p className="break-words text-ui font-medium">{title}</p>
                                            <p className="text-small tabular-nums text-secondary">
                                                {clock(startMinute)}–{clock(end)}
                                            </p>
                                            <p className="mt-1 break-words text-ui">{why}</p>
                                            <div className="mt-2 flex gap-2">
                                                <Button
                                                    data-accept
                                                    aria-label={`Accept: ${which}`}
                                                    loading={busy.has(id)}
                                                    onClick={() => answer(id, onAccept)}
                                                >
                                                    Accept
                                                </Button>
                                                <Button
                                                    variant="text"
                                                    aria-label={`Dismiss: ${which}`}
                                                    disabled={busy.has(id)}
                                                    onClick={() => answer(id, onDismiss)}
                                                >
                                                    Dismiss
                                                </Button>
                                            </div>
                                        </li>
                                    );
                                })}
                        </ul>
                    </section>
                ))}
            </div>
        </PanelShell>
    );
}
