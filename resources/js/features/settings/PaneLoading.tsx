import { Button } from '@/components/ui/Button';
import { Spinner } from '@/components/ui/Spinner';

/** What a settings pane shows until its data is there. */
export function PaneLoading({ failure, onRetry }: { failure: string | null; onRetry: () => void }) {
    return (
        <div className="mt-3 border-t border-hairline pt-5 text-ui text-secondary">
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
