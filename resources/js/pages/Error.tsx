import { Head } from '@inertiajs/react';
import { BRAND_NAME } from '@/brand';

type Props = { error: { status: number; message: string } };

export default function Error({ error }: Props) {
    return (
        <>
            <Head title={String(error.status)} />
            <main className="mx-auto w-full max-w-[720px] px-6 py-24 sm:px-24">
                <p className="text-small text-secondary">{BRAND_NAME}</p>
                <h1 className="mt-2 text-title text-text">{error.status}</h1>
                <p className="mt-4 text-body text-secondary">
                    {error.status === 404 ? 'This page does not exist.' : error.message}
                </p>
                <p className="mt-4 text-body">
                    <a
                        href="/"
                        className="text-accent-text underline underline-offset-2 hover:brightness-125 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent-text"
                    >
                        Go back to {BRAND_NAME}
                    </a>
                </p>
            </main>
        </>
    );
}
