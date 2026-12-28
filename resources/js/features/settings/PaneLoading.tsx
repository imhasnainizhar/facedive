import type { ReactNode } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';
import { cx } from '@/components/ui/cx';
import { CARD } from './kit';

/** What a settings pane shows until its data is there. */
type Props = {
    failure: string | null;
    onRetry: () => void;
    /** What stands above, data or not. */
    children?: ReactNode;
};

export function PaneLoading({ failure, onRetry, children }: Props) {
    return (
        <div className={cx('mt-4 flex flex-col gap-4 p-4 text-ui text-secondary sm:px-5', CARD)}>
            {children}
            {failure === null ? (
                <p role="status" className="flex items-center gap-2">
                    <Spinner />
                    Loading
                </p>
            ) : (
                <div className="flex flex-col items-start gap-3">
                    <p role="alert" className="text-danger">
                        {failure}
                    </p>
                    <Button onClick={onRetry}>Try again</Button>
                </div>
            )}
        </div>
    );
}
