import { Link } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { buttonClasses } from '@/components/ui/Button';
import type { Mode } from '@/types';
import { BRAND_NAME } from '@/brand';
import { signUpLabel } from './signUp';

const navLink =
    'inline-flex min-h-9 items-center whitespace-nowrap rounded-row px-3 text-ui font-medium text-secondary hover:bg-hover hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:min-h-11';

export function SiteNav({ mode }: { mode: Mode }) {
    const bar = useRef<HTMLElement>(null);
    // One main button per view (MASTER, Never): this one is quiet while the page shows its own.
    const [quiet, setQuiet] = useState(true);

    useEffect(() => {
        const shown = new Set<Element>();
        const watch = new IntersectionObserver(
            (entries) => {
                for (const entry of entries) {
                    if (entry.isIntersecting) shown.add(entry.target);
                    else shown.delete(entry.target);
                }
                setQuiet(shown.size > 0);
            },
            // What is behind the bar is not on screen.
            { rootMargin: '-68px 0px 0px' },
        );
        document.querySelectorAll('[data-main-button]').forEach((button) => watch.observe(button));
        return () => watch.disconnect();
    }, []);

    useEffect(() => {
        const update = () => bar.current?.toggleAttribute('data-condensed', window.scrollY > 48);
        update();
        window.addEventListener('scroll', update, { passive: true });
        return () => window.removeEventListener('scroll', update);
    }, []);

    return (
        <header ref={bar} className="l-nav fixed inset-x-3 top-3 z-40 mx-auto h-14 max-w-[1120px]">
            <span aria-hidden="true" className="l-nav-wide" />
            <span aria-hidden="true" className="l-nav-tight" />
            <div className="relative flex h-full items-center justify-between gap-2 px-3">
                <div className="l-nav-start flex items-center gap-1">
                    <Link
                        href="/"
                        aria-label={`${BRAND_NAME}, home`}
                        className="mr-3 inline-flex min-h-9 items-center rounded-row px-1 text-wordmark focus-visible:outline-2 focus-visible:outline-accent-text pointer-coarse:min-h-11"
                    >
                        {BRAND_NAME}
                    </Link>
                    <nav aria-label="Main" className="flex items-center gap-1 max-sm:hidden">
                        <a className={navLink} href="#features">
                            Features
                        </a>
                        <a className={navLink} href="#self-host">
                            Self-host
                        </a>
                    </nav>
                </div>
                <div className="l-nav-end flex items-center gap-1">
                    <Link href="/login" className={navLink}>
                        Sign in
                    </Link>
                    <Link href="/register" className={buttonClasses({ variant: quiet ? 'quiet' : 'primary' })}>
                        {signUpLabel(mode)}
                    </Link>
                </div>
            </div>
        </header>
    );
}
