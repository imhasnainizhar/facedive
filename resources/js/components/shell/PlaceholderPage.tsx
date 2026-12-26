import { Head } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { BRAND_NAME } from '@/brand';

/** What every page shows until its slice builds it. Replace the page, delete nothing here that another page uses. */
export function PlaceholderPage({ name, children }: { name: string; children?: ReactNode }) {
    return (
        <>
            <Head title={name} />
            <main className="mx-auto w-full max-w-[720px] px-6 py-24 sm:px-24">
                <p className="text-small text-secondary">{BRAND_NAME}</p>
                <h1 className="mt-2 text-title text-text">{name}</h1>
                <p className="mt-4 text-body text-secondary">This page is not built yet.</p>
                {children}
            </main>
        </>
    );
}
