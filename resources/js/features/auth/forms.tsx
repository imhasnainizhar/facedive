import { Form, Link, router } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/Button';
import { TextField } from '@/components/ui/TextField';
import { AuthLayout, authLink } from './AuthLayout';

/** The first message for a field; the server sends one string per field. */
function first(error: string | undefined): string | undefined {
    return error === undefined || error === '' ? undefined : error;
}

export function LoginForm() {
    return (
        <AuthLayout
            title="Sign in"
            heading="Sign in"
            footer={
                <p>
                    New here?{' '}
                    <Link href="/register" className={authLink}>
                        Create an account
                    </Link>
                </p>
            }
        >
            <Form
                action="/login"
                method="post"
                noValidate
                resetOnSuccess={['password']}
                className="flex flex-col gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <TextField
                            label="Email"
                            name="email"
                            type="email"
                            autoComplete="email"
                            autoFocus
                            required
                            error={first(errors.email)}
                        />
                        <TextField
                            label="Password"
                            name="password"
                            type="password"
                            autoComplete="current-password"
                            required
                            error={first(errors.password)}
                        />
                        <Link href="/forgot-password" className={`${authLink} self-start text-ui`}>
                            Forgot your password?
                        </Link>
                        <Button type="submit" variant="primary" loading={processing} className="w-full">
                            Sign in
                        </Button>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}

export function RegisterForm({ signupOpen }: { signupOpen: boolean }) {
    // Read once from the browser at sign-up (BR-ACC-13); the server falls back to UTC if it does not know the name.
    const [timezone] = useState(() => Intl.DateTimeFormat().resolvedOptions().timeZone);
    const signIn = (
        <p>
            Already have an account?{' '}
            <Link href="/login" className={authLink}>
                Sign in
            </Link>
        </p>
    );

    if (!signupOpen) {
        return (
            <AuthLayout title="Create your account" heading="Sign-up is closed" footer={signIn}>
                <p className="text-ui text-secondary">
                    This installation is not taking new accounts; ask whoever runs it to open sign-up, or sign in if you
                    already have one.
                </p>
            </AuthLayout>
        );
    }

    return (
        <AuthLayout title="Create your account" heading="Create your account" footer={signIn}>
            <Form
                action="/register"
                method="post"
                noValidate
                resetOnSuccess={['password']}
                className="flex flex-col gap-4"
            >
                {({ errors, processing }) => (
                    <>
                        <input type="hidden" name="timezone" value={timezone} />
                        <TextField
                            label="Name"
                            name="name"
                            type="text"
                            autoComplete="name"
                            autoFocus
                            required
                            error={first(errors.name)}
                        />
                        <TextField
                            label="Email"
                            name="email"
                            type="email"
                            autoComplete="email"
                            required
                            error={first(errors.email)}
                        />
                        <TextField
                            label="Password"
                            name="password"
                            type="password"
                            autoComplete="new-password"
                            required
                            minLength={10}
                            hint="At least 10 characters."
                            error={first(errors.password)}
                        />
                        <Button type="submit" variant="primary" loading={processing} className="w-full">
                            Create account
                        </Button>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}

export function ForgotForm() {
    return (
        <AuthLayout
            title="Reset your password"
            heading="Reset your password"
            intro="Enter your email and we will send a link if it has an account."
            footer={
                <Link href="/login" className={authLink}>
                    Back to sign in
                </Link>
            }
        >
            <Form action="/forgot-password" method="post" noValidate className="flex flex-col gap-4">
                {({ errors, processing }) => (
                    <>
                        <TextField
                            label="Email"
                            name="email"
                            type="email"
                            autoComplete="email"
                            autoFocus
                            required
                            error={first(errors.email)}
                        />
                        <Button type="submit" variant="primary" loading={processing} className="w-full">
                            Send reset link
                        </Button>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}

/** The reset link carries `#token=...&email=...`, so the token never reaches a server log. */
function resetParams(hash: string): { token: string; email: string } | null {
    const params = new URLSearchParams(hash.replace(/^#/, ''));
    const token = params.get('token');
    return token === null || token === '' ? null : { token, email: params.get('email') ?? '' };
}

export function ResetForm() {
    // Read once, kept in memory, and taken out of the address bar so it is not left in history or a screenshot.
    const [link] = useState(() => resetParams(window.location.hash));
    useEffect(() => {
        if (window.location.hash !== '') {
            // Through the router, because Inertia keeps the hash in its own copy of the address and would put it back.
            router.replace({
                url: window.location.pathname + window.location.search,
                preserveState: true,
                preserveScroll: true,
            });
        }
    }, []);

    if (link === null) {
        return (
            <AuthLayout title="Choose a new password" heading="This link does not work">
                <p className="text-ui text-secondary">
                    The reset link is missing or incomplete.{' '}
                    <Link href="/forgot-password" className={authLink}>
                        Ask for a new one
                    </Link>
                    .
                </p>
            </AuthLayout>
        );
    }

    return (
        <AuthLayout
            title="Choose a new password"
            heading="Choose a new password"
            footer={
                <Link href="/login" className={authLink}>
                    Back to sign in
                </Link>
            }
        >
            <Form action="/reset-password" method="post" noValidate className="flex flex-col gap-4">
                {({ errors, processing }) => (
                    <>
                        <input type="hidden" name="token" value={link.token} />
                        {link.email === '' ? (
                            <TextField
                                label="Email"
                                name="email"
                                type="email"
                                autoComplete="email"
                                required
                                error={first(errors.email)}
                            />
                        ) : (
                            <div>
                                <input type="hidden" name="email" value={link.email} />
                                <p className="text-ui text-secondary">{link.email}</p>
                                {first(errors.email) ? (
                                    <p className="mt-1.5 text-small text-danger">{first(errors.email)}</p>
                                ) : null}
                            </div>
                        )}
                        <TextField
                            label="New password"
                            name="password"
                            type="password"
                            autoComplete="new-password"
                            autoFocus
                            required
                            minLength={10}
                            hint="At least 10 characters."
                            error={first(errors.password) ?? first(errors.token)}
                        />
                        <Button type="submit" variant="primary" loading={processing} className="w-full">
                            Change password
                        </Button>
                    </>
                )}
            </Form>
        </AuthLayout>
    );
}
