import type { ReactNode } from 'react';

/** Words on the left, the control or status chip on the right; one above the other on phones. */
export function Row({ control, children }: { control?: ReactNode; children: ReactNode }) {
    return (
        <div className="flex flex-col items-start gap-3 py-3 sm:flex-row sm:items-center sm:justify-between sm:gap-4">
            <div className="flex min-w-0 flex-1 flex-col gap-1 self-stretch">{children}</div>
            {control}
        </div>
    );
}
