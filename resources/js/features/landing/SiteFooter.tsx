import { Link } from '@inertiajs/react';
import type { Mode } from '@/types';
import { BRAND_NAME } from '@/brand';
import { signUpLabel } from './signUp';

const footLink =
    'inline-flex min-h-7 items-center self-start rounded-row text-ui text-secondary hover:text-text focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:min-h-11';

/** Only links that lead somewhere that exists. */
export function SiteFooter({ mode }: { mode: Mode }) {
    return (
        <footer className="relative pb-8 pt-16">
            <div className="mx-auto w-full max-w-[1120px] px-4 md:px-8">
                <div className="flex flex-wrap justify-between gap-x-16 gap-y-10 border-t border-hairline pt-12">
                    <div className="flex max-w-[360px] flex-[1_1_260px] flex-col gap-3">
                        <Link
                            href="/"
                            aria-label={`${BRAND_NAME}, home`}
                            className="self-start rounded-row text-wordmark focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text"
                        >
                            {BRAND_NAME}
                        </Link>
                        <p className="text-ui text-secondary">Tasks, a calendar and an agent that plans your week.</p>
                    </div>
                    <div className="grid max-w-[360px] flex-[1_1_260px] grid-cols-2 gap-8">
                        <nav aria-label="Product" className="flex flex-col gap-0.5">
                            <h2 className="mb-2 text-ui font-semibold">Product</h2>
                            <a className={footLink} href="#features">
                                Features
                            </a>
                            <a className={footLink} href="#self-host">
                                Self-host
                            </a>
                        </nav>
                        <nav aria-label="Account" className="flex flex-col gap-0.5">
                            <h2 className="mb-2 text-ui font-semibold">Account</h2>
                            <Link className={footLink} href="/login">
                                Sign in
                            </Link>
                            <Link className={footLink} href="/register">
                                {signUpLabel(mode)}
                            </Link>
                        </nav>
                    </div>
                </div>
                <p className="mt-12 text-small text-secondary">
                    © {new Date().getFullYear()} {BRAND_NAME}
                </p>
            </div>
        </footer>
    );
}
