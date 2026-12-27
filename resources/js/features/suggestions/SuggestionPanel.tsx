// One suggestion, opened: when it would be, why it is there, and the person's answer (BH-MEM-19, BH-MEM-20).

import { Button } from '@/components/ui';
import { clock, MINUTES_PER_DAY, shortDate } from '@/features/calendar/dates';
import { PanelShell } from '@/features/calendar/ItemPanel';
import type { Suggestion } from '@/types';

type Props = {
    suggestion: Suggestion;
    busy: boolean;
    onAccept: () => void;
    onDismiss: () => void;
    onClose: () => void;
};

export function SuggestionPanel({ suggestion, busy, onAccept, onDismiss, onClose }: Props) {
    const { title, dueOn, startMinute, durationMinutes, why } = suggestion;
    const end = Math.min(MINUTES_PER_DAY, startMinute + durationMinutes);

    return (
        <PanelShell label="Suggestion" onClose={onClose}>
            <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-5 pb-5">
                <h3 className="break-words text-heading">{title}</h3>
                <p className="text-ui tabular-nums text-secondary">
                    {shortDate(dueOn)}, {clock(startMinute)}–{clock(end)} · not added yet
                </p>
                <p className="break-words text-ui">{why}</p>
                <div className="flex gap-2">
                    <Button loading={busy} onClick={onAccept}>
                        Accept
                    </Button>
                    <Button variant="text" disabled={busy} onClick={onDismiss}>
                        Dismiss
                    </Button>
                </div>
            </div>
        </PanelShell>
    );
}
