import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { SharedProps } from '@/types';
import { BRAND_NAME } from '@/brand';

type Props = { title: string; heading: string; intro?: string; children: ReactNode; footer?: ReactNode };

/** One centred column, wordmark above, nothing else on the page. Shared by sign in, sign up, forgot and reset. */
export function AuthLayout({ title, heading, intro, children, footer }: Props) {
    const { flash } = usePage<SharedProps>().props;

    return (
        <>
            <Head title={title} />
            <main className="flex min-h-screen flex-col items-center px-4 pb-16 pt-[12vh] max-[480px]:pt-10">
                <Link
                    href="/"
                    aria-label={`${BRAND_NAME}, home`}
                    className="rounded-row text-wordmark focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:flex pointer-coarse:min-h-11 pointer-coarse:items-center"
                >
                    {BRAND_NAME}
                </Link>
                <div className="mt-10 w-full max-w-[360px]">
                    <h1 className="text-heading text-text">{heading}</h1>
                    {intro ? <p className="mt-1 text-ui text-secondary">{intro}</p> : null}
                    {flash.status ? (
                        <p role="status" className="mt-4 rounded-row bg-selected px-3 py-2 text-ui text-text">
                            {flash.status}
                        </p>
                    ) : null}
                    <div className="mt-6">{children}</div>
                    {footer ? <div className="mt-6 text-ui text-secondary">{footer}</div> : null}
                </div>
            </main>
        </>
    );
}

export const authLink =
    'rounded-row text-accent-text underline underline-offset-2 hover:brightness-125 pointer-coarse:inline-flex pointer-coarse:min-h-11 pointer-coarse:items-center focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text';
