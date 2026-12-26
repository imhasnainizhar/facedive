import { Link } from '@inertiajs/react';
import { buttonClasses } from '@/components/ui/Button';
import type { Mode } from '@/types';
import { BRAND_NAME } from '@/brand';

const navLink =
    'inline-flex min-h-9 items-center whitespace-nowrap rounded-row px-3 text-ui font-medium text-text hover:bg-hover active:bg-selected focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:min-h-11';

/** The label of the sign-up button: self-host has no plans, so it never says "free". */
export function signUpLabel(mode: Mode): string {
    return mode === 'platform' ? 'Start free' : 'Get started';
}

export function SiteNav({ mode }: { mode: Mode }) {
    return (
        <div className="mx-auto w-full max-w-[1440px] px-11 max-[999px]:px-4">
            <header className="grid h-16 grid-cols-[1fr_auto_1fr] items-center gap-x-4 max-[700px]:flex max-[700px]:h-auto max-[700px]:flex-wrap max-[700px]:pt-2.5">
                <nav aria-label="Main" className="-ml-3 flex items-center gap-1 max-[700px]:hidden">
                    <a className={navLink} href="#features">
                        Features
                    </a>
                    <a className={navLink} href="#self-host">
                        Self-host
                    </a>
                </nav>
                <Link
                    href="/"
                    aria-label={`${BRAND_NAME}, home`}
                    className="rounded-row text-wordmark focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text max-[700px]:flex-1 pointer-coarse:flex pointer-coarse:min-h-11 pointer-coarse:items-center"
                >
                    {BRAND_NAME}
                </Link>
                <div className="flex items-center justify-end gap-2">
                    <Link href="/login" className={navLink}>
                        Sign in
                    </Link>
                    <Link href="/register" className={buttonClasses({ variant: 'quiet' })}>
                        {signUpLabel(mode)}
                    </Link>
                </div>
            </header>
        </div>
    );
}
