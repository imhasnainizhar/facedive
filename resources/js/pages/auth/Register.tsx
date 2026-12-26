import { usePage } from '@inertiajs/react';
import { RegisterForm } from '@/features/auth/forms';
import type { RegisterProps, SharedProps } from '@/types';

export default function Register() {
    const { signupOpen } = usePage<SharedProps & RegisterProps>().props;

    return <RegisterForm signupOpen={signupOpen} />;
}
