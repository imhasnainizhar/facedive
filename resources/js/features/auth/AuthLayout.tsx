import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import type { SharedProps } from '@/types';
import { BRAND_NAME } from '@/brand';

type FrameProps = { heading: string; intro?: string; notice?: string | null; children: ReactNode; footer?: ReactNode };

/** The frame of every signed-out page and the error page: one centred column, wordmark above, one card. */
export function CentredCard({ heading, intro, notice, children, footer }: FrameProps) {
    return (
        <main className="flex min-h-screen flex-col items-center px-4 pb-16 pt-[12vh] max-[480px]:pt-10">
            <Link
                href="/"
                aria-label={`${BRAND_NAME}, home`}
                className="rounded-row text-wordmark focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text pointer-coarse:flex pointer-coarse:min-h-11 pointer-coarse:items-center"
            >
                {BRAND_NAME}
            </Link>
            <div className="mt-8 w-full max-w-[408px] rounded-card bg-card p-6 shadow-raised">
                <h1 className="text-heading text-text">{heading}</h1>
                {intro ? <p className="mt-1 text-ui text-secondary">{intro}</p> : null}
                {notice ? (
                    <p role="status" className="mt-4 rounded-row bg-selected px-3 py-2 text-ui text-text">
                        {notice}
                    </p>
                ) : null}
                <div className="mt-6">{children}</div>
                {footer ? <div className="mt-6 text-ui text-secondary">{footer}</div> : null}
            </div>
        </main>
    );
}

type Props = Omit<FrameProps, 'notice'> & { title: string };

export function AuthLayout({ title, ...frame }: Props) {
    const { flash } = usePage<SharedProps>().props;

    return (
        <>
            <Head title={title} />
            <CentredCard {...frame} notice={flash.status} />
        </>
    );
}

export const authLink =
    'rounded-row text-accent-text underline underline-offset-2 hover:brightness-125 pointer-coarse:inline-flex pointer-coarse:min-h-11 pointer-coarse:items-center focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text';
