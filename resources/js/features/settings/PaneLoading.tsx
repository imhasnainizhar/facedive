import type { ReactNode } from 'react';
import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';

/** What a settings pane shows until its data is there. */
type Props = {
    failure: string | null;
    onRetry: () => void;
    /** What stands above, data or not. */
    children?: ReactNode;
};

export function PaneLoading({ failure, onRetry, children }: Props) {
    return (
        <div className="mt-3 border-t border-hairline pt-5 text-ui text-secondary">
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
