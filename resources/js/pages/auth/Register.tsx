import { usePage } from '@inertiajs/react';
import { PlaceholderPage } from '@/components/shell/PlaceholderPage';
import type { RegisterProps, SharedProps } from '@/types';

export default function Register() {
    const { signupOpen } = usePage<SharedProps & RegisterProps>().props;

    return (
        <PlaceholderPage name="Register">
            <p className="mt-2 text-ui text-secondary">Sign-up is {signupOpen ? 'open' : 'closed'}.</p>
        </PlaceholderPage>
    );
}
