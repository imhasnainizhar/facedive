import { Link } from '@inertiajs/react';
import { AuthLayout, authLink } from '@/features/auth/AuthLayout';

type Props = { message: string };

/** Why a connection cannot go on, shown where the person stands: nothing here sends them back to the app. */
export default function Problem({ message }: Props) {
    return (
        <AuthLayout
            title="Cannot connect"
            heading="This app cannot be connected"
            footer={
                <Link href="/calendar" className={authLink}>
                    Back to Facedive
                </Link>
            }
        >
            <p role="alert" className="break-words text-ui">
                {message}
            </p>
        </AuthLayout>
    );
}
