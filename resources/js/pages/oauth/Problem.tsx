import { Link } from '@inertiajs/react';
import { AuthLayout, authLink } from '@/features/auth/AuthLayout';
import { billingWall } from '@/features/billing/access';
import { PlanNotice, goToPlan } from '@/features/billing/NeedsPro';

type Props = { message: string; code?: string | null };

/** Why a connection cannot go on, shown where the person stands: nothing here sends them back to the app. */
export default function Problem({ message, code }: Props) {
    const wall = billingWall(code);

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
            {wall === null ? (
                <p role="alert" className="break-words text-ui">
                    {message}
                </p>
            ) : (
                <PlanNotice wall={{ ...wall, sentence: message }} onPlan={goToPlan} className="break-words" />
            )}
        </AuthLayout>
    );
}
