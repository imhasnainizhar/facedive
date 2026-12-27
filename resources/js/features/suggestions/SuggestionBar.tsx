import { Button, cx, Icon } from '@/components/ui';

type Props = {
    ids: string[];
    busy: boolean;
    /** Why the week's suggestions could not be read; null when they were. */
    failed: string | null;
    onAccept: (ids: string[]) => void;
    onDismiss: (ids: string[]) => void;
    onRetry: () => void;
    /** Where the week shows one day at a time: opens the list of all of them. */
    onReview: (() => void) | null;
};

const ROW = 'flex flex-wrap items-center gap-x-2 py-1 md:px-8';

export function SuggestionBar({ ids, busy, failed, onAccept, onDismiss, onRetry, onReview }: Props) {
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
                    <p
                        role="status"
                        // With one button more, the count gets a line of its own and the buttons stay together.
                        className={cx(
                            'flex flex-1 items-center gap-2 text-ui text-secondary',
                            onReview && 'basis-full',
                        )}
                    >
                        <Icon name="sparkles" size={14} />
                        {ids.length === 1 ? '1 suggestion, not added yet' : `${ids.length} suggestions, not added yet`}
                    </p>
                    {onReview === null ? null : (
                        <Button variant="text" onClick={onReview}>
                            See all
                        </Button>
                    )}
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
