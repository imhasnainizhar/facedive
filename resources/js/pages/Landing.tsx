import { Head } from '@inertiajs/react';
import { LandingPage } from '@/features/landing';
import { BRAND_NAME } from '@/brand';

export default function Landing() {
    return (
        <>
            <Head title={`${BRAND_NAME}: your week, planned`} />
            <LandingPage />
        </>
    );
}
