// The page where a person lets an app in (BH-CON-07, BR-CON-08). Allow and Cancel are one ordinary form post, because
// the answer is a redirect to the app's own site, which a background request could not follow.

import { usePage } from '@inertiajs/react';
import { useRef } from 'react';
import { buttonClasses } from '@/components/ui/Button';
import { Icon } from '@/components/ui/Icon';
import { AuthLayout } from '@/features/auth/AuthLayout';
import type { SharedProps } from '@/types';
import { cleanName, permissionsOf, MAY_NOT } from './consent';

export type ConsentProps = {
    app: { name: string; host: string; verified: boolean };
    scopes: string[];
    request: string;
};

const BUTTON = 'flex-1 basis-0';

function csrfToken(): string {
    return document.querySelector('meta[name="csrf-token"]')?.getAttribute('content') ?? '';
}

export function Consent({ app, scopes, request }: ConsentProps) {
    const { user } = usePage<SharedProps>().props;
    const token = useRef<HTMLInputElement>(null);
    const name = cleanName(app.name);
    const permissions = permissionsOf(scopes);

    return (
        <AuthLayout title="Connect an app" heading="Connect an app" intro="An app asks to use your Facedive.">
            <form
                method="post"
                action="/oauth/authorize"
                onSubmit={() => {
                    // Read when sent: the token changes when the person signs in.
                    if (token.current !== null) token.current.value = csrfToken();
                }}
                className="flex flex-col gap-5"
            >
                <input type="hidden" name="request" value={request} />
                <input ref={token} type="hidden" name="_token" defaultValue="" />

                <section aria-labelledby="consent-app" className="flex flex-col gap-1">
                    <p className="text-small text-secondary">The app calls itself</p>
                    <p id="consent-app" className="break-words text-body font-semibold">
                        {name}
                    </p>
                    <p className="text-ui text-secondary">
                        After you answer, you go to <span className="break-all font-medium text-text">{app.host}</span>
                    </p>
                </section>

                {app.verified ? null : (
                    <p role="note" className="rounded-row bg-selected px-3 py-2 text-ui text-text">
                        <span className="font-medium">Facedive could not check who runs this app.</span> The name above
                        is only what the app calls itself.
                    </p>
                )}

                <section aria-labelledby="consent-may" className="flex flex-col gap-2">
                    <h2 id="consent-may" className="text-ui font-medium">
                        If you allow it, it can
                    </h2>
                    <ul className="flex flex-col gap-1.5">
                        {permissions.map(({ text, known }) => (
                            <li key={text} className="flex gap-2 text-ui">
                                <Icon
                                    name={known ? 'check' : 'more'}
                                    size={16}
                                    aria-hidden="true"
                                    className="mt-0.5 flex-none text-secondary"
                                />
                                <span className="min-w-0 break-words">{text}</span>
                            </li>
                        ))}
                    </ul>
                </section>

                <section aria-labelledby="consent-not" className="flex flex-col gap-2">
                    <h2 id="consent-not" className="text-ui font-medium">
                        It cannot
                    </h2>
                    <ul className="flex flex-col gap-1.5">
                        {MAY_NOT.map((text) => (
                            <li key={text} className="flex gap-2 text-ui">
                                <Icon
                                    name="x"
                                    size={16}
                                    aria-hidden="true"
                                    className="mt-0.5 flex-none text-secondary"
                                />
                                <span>{text}</span>
                            </li>
                        ))}
                    </ul>
                    <p className="text-small text-secondary">
                        You can undo what it changes for 30 days, and disconnect it at any time in Settings, under
                        Connected apps.
                    </p>
                </section>

                {user === null ? null : (
                    <p className="break-words text-small text-secondary">
                        Signed in as <span className="text-text">{user.name}</span> ({user.email})
                    </p>
                )}

                <p className="text-ui text-text">Allow it only if you just started this connection yourself.</p>

                <div className="flex gap-2">
                    <button
                        type="submit"
                        name="allow"
                        value="true"
                        className={`${buttonClasses({ variant: 'primary', size: 'lg' })} ${BUTTON}`}
                    >
                        Allow
                    </button>
                    <button
                        type="submit"
                        name="allow"
                        value="false"
                        className={`${buttonClasses({ variant: 'quiet', size: 'lg' })} ${BUTTON}`}
                    >
                        Cancel
                    </button>
                </div>
            </form>
        </AuthLayout>
    );
}
