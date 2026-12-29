import { Head } from '@inertiajs/react';
import { BRAND_NAME } from '@/brand';
import { CentredCard, authLink } from '@/features/auth/AuthLayout';

type Props = { error: { status: number; message: string } };

export default function Error({ error }: Props) {
    return (
        <>
            <Head title={String(error.status)} />
            <CentredCard heading={String(error.status)}>
                <p className="text-body text-secondary">
                    {error.status === 404 ? 'This page does not exist.' : error.message}
                </p>
                <p className="mt-4 text-body">
                    <a href="/" className={authLink}>
                        Go back to {BRAND_NAME}
                    </a>
                </p>
            </CentredCard>
        </>
    );
}
