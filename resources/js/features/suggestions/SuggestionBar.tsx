import { Button, Icon } from '@/components/ui';

type Props = {
    ids: string[];
    busy: boolean;
    /** Why the week's suggestions could not be read; null when they were. */
    failed: string | null;
    onAccept: (ids: string[]) => void;
    onDismiss: (ids: string[]) => void;
    onRetry: () => void;
};

const ROW = 'flex flex-wrap items-center gap-x-2 py-1 md:px-8';

export function SuggestionBar({ ids, busy, failed, onAccept, onDismiss, onRetry }: Props) {
    return (
        <>
            {failed === null ? null : (
                <div className={ROW}>
                    <p role="alert" className="flex-1 text-ui text-danger">
                        Could not load suggestions. {failed}
                    </p>
                    <Button variant="text" onClick={onRetry}>
                        Try again
                    </Button>
                </div>
            )}
            {ids.length === 0 ? null : (
                <div role="group" aria-label="Suggestions" className={ROW}>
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
            )}
        </>
    );
}
