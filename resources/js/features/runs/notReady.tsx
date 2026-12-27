// What the form and an open run do about a power that is not ready: say where to set it up, and look again when the
// person comes back from there.

import { router } from '@inertiajs/react';
import { useEffect } from 'react';
import { cx } from '@/components/ui/cx';

export function SetUpLink({ href, label, className }: { href: string; label: string; className?: string | undefined }) {
    return (
        <a
            href={href}
            target="_blank"
            rel="noopener noreferrer"
            className={cx(
                'text-accent-text underline underline-offset-2 hover:brightness-125 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text',
                className,
            )}
        >
            {label}
            <span className="sr-only"> (opens in a new tab)</span>
        </a>
    );
}

/** A key, routine or app is added in the tab the link opened: ask for `runs` again when the person returns. */
export function useRunsOnReturn(): void {
    useEffect(() => {
        function refresh() {
            if (document.visibilityState === 'visible') router.reload({ only: ['runs'] });
        }
        document.addEventListener('visibilitychange', refresh);
        return () => document.removeEventListener('visibilitychange', refresh);
    }, []);
}
