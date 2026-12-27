// All suggestions of the week on screen at once (BH-MEM-19).

import { Button, Icon } from '@/components/ui';

type Props = {
    ids: string[];
    busy: boolean;
    onAccept: (ids: string[]) => void;
    onDismiss: (ids: string[]) => void;
};

export function SuggestionBar({ ids, busy, onAccept, onDismiss }: Props) {
    if (ids.length === 0) return null;

    return (
        <div role="group" aria-label="Suggestions" className="flex flex-wrap items-center gap-x-2 py-1 md:px-8">
            <p role="status" className="flex flex-1 items-center gap-2 text-ui text-secondary">
                <Icon name="sparkles" size={14} />
                {ids.length === 1 ? '1 suggestion, not added yet' : `${ids.length} suggestions, not added yet`}
            </p>
            <Button loading={busy} onClick={() => onAccept(ids)}>
                Accept all
            </Button>
            <Button variant="text" disabled={busy} onClick={() => onDismiss(ids)}>
                Dismiss all
            </Button>
        </div>
    );
}
